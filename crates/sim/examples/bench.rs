//! Speed benchmark (milestone M8): the 1936 start run hour by hour with the slice's systems, timing each hour.
//!
//!   cargo run --release -p sim --example bench -- [idle|war|march] [hours]
//!
//! `idle` (default) matches the original's measurement P1a (`docs/PROFILING.md`): 1 January 1936 12:00 to 31 January
//! 04:00, 712 game hours, nobody gives an order. `war <ATTACKER> <DEFENDER>` (default GER POL) declares a war at the
//! first hour and sends every division of the attacker next to the defender into the defender's nearest province, to
//! load movement and combat; `march` sends every division at once to where the next division of its country stands
//! (pathfinding and movement); the original has no measurement matching these two. Needs `HOI4_DIR`.
//!
//! The times are wall-clock times of this process (the simulation itself never reads a clock). They cover only what
//! the slice models (movement, combat, organisation, research, production, supply with its daily hub tables and
//! hourly stored supply): no AI, politics, air, navy or weather, so they are not a like-for-like comparison with the
//! original's full tick.

use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use sim::command::{Command, CommandKind, Issuer};
use sim::{Rules, Setup, Simulation, World};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let scenario = args.first().map_or("idle", String::as_str);
    let war = scenario == "war";
    let march = scenario == "march";
    if !war && !march && scenario != "idle" {
        eprintln!("usage: bench [idle|war|march] [hours] [ATTACKER DEFENDER]");
        return ExitCode::from(2);
    }
    let hours: usize = args.get(1).and_then(|h| h.parse().ok()).unwrap_or(712);
    let attacker = args.get(2).map_or("GER", String::as_str);
    let defender = args.get(3).map_or("POL", String::as_str);
    let Ok(dir) = std::env::var("HOI4_DIR") else {
        eprintln!("set HOI4_DIR to the game directory");
        return ExitCode::FAILURE;
    };

    let started = Instant::now();
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let loaded = started.elapsed();
    let map = match map::load_province_map(&vfs, &db.provinces) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("province map: {e}");
            return ExitCode::FAILURE;
        }
    };
    let terrain = map::load_indexed_layer(&vfs, map::MapLayer::Terrain).ok();
    let (rules, _) = Rules::from_game(&db, &map, terrain.as_ref());
    let world = match World::from_database(&db, &Setup::default()) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let built = started.elapsed();
    let mut sim = Simulation::with_rules(world, rules);
    for system in sim::slice_systems() {
        sim.add_system(system);
    }

    if war {
        let (Some(a), Some(d)) = (data::Tag::parse(attacker), data::Tag::parse(defender)) else {
            eprintln!("bad tags {attacker} {defender}");
            return ExitCode::from(2);
        };
        let world = sim.world();
        let mut orders = Vec::new();
        for (id, division) in &world.divisions {
            if division.owner != a {
                continue;
            }
            let Some(node) = sim.rules().network.nodes.get(&division.location) else { continue };
            if let Some(edge) = node
                .edges
                .iter()
                .filter(|e| world.province_control.get(&e.to) == Some(&d))
                .min_by_key(|e| (e.cost, e.to))
            {
                orders.push((*id, edge.to));
            }
        }
        let first = world.time.plus_hours(1);
        let mut commands = vec![CommandKind::DeclareWar { attacker: a, defender: d }];
        commands
            .extend(orders.iter().map(|(division, target)| CommandKind::Move { division: *division, target: *target }));
        println!("war: {a} attacks {d} with {} divisions", orders.len());
        for (i, kind) in commands.into_iter().enumerate() {
            // The war first, the moves an hour later.
            let tick = if i == 0 { first } else { first.plus_hours(1) };
            if let Err(e) = sim.submit(Command { tick, issuer: Issuer(0), kind }) {
                eprintln!("{e}");
            }
        }
    }

    if march {
        // Every division marches to where the next division of its country (by id) stands: long paths inside the
        // country's own territory, all at once.
        let world = sim.world();
        let ids: Vec<_> = world.divisions.keys().copied().collect();
        let mut orders = Vec::new();
        for (i, id) in ids.iter().enumerate() {
            let owner = world.divisions[id].owner;
            let target = ids[i + 1..].iter().chain(&ids[..i]).map(|o| &world.divisions[o]).find(|d| d.owner == owner);
            if let Some(t) = target.filter(|t| t.location != world.divisions[id].location) {
                orders.push((*id, t.location));
            }
        }
        let tick = world.time.plus_hours(1);
        println!("march: {} divisions ordered", orders.len());
        for (division, target) in orders {
            if let Err(e) =
                sim.submit(Command { tick, issuer: Issuer(0), kind: CommandKind::Move { division, target } })
            {
                eprintln!("{e}");
            }
        }
    }

    let mut per_hour = Vec::with_capacity(hours);
    let mut moving_max = 0;
    let mut battles_max = 0;
    let run_started = Instant::now();
    for _ in 0..hours {
        let t = Instant::now();
        sim.step();
        per_hour.push(t.elapsed().as_secs_f64() * 1000.0);
        battles_max = battles_max.max(sim.world().battles.len());
        moving_max = moving_max.max(sim.world().divisions.values().filter(|d| d.movement.is_some()).count());
    }
    let total = run_started.elapsed().as_secs_f64();
    let mut sorted = per_hour.clone();
    sorted.sort_by(f64::total_cmp);
    let mean = per_hour.iter().sum::<f64>() / hours.max(1) as f64;
    let at = |q: f64| sorted.get(((sorted.len() as f64 - 1.0) * q).round() as usize).copied().unwrap_or(0.0);
    let world = sim.world();
    println!(
        "{scenario}: {hours} hours to {}, {} divisions, at most {battles_max} battles and {moving_max} divisions moving at once, hash {:016x}",
        world.time,
        world.divisions.len(),
        sim.hash()
    );
    println!(
        "per hour: mean {mean:.3} ms, median {:.3} ms, 99% {:.3} ms, max {:.3} ms; per day {:.1} ms; total {total:.2} s",
        at(0.5),
        at(0.99),
        at(1.0),
        mean * 24.0
    );
    println!(
        "loading: data {:.2} s, map, rules and world {:.2} s",
        loaded.as_secs_f64(),
        (built - loaded).as_secs_f64()
    );
    ExitCode::SUCCESS
}
