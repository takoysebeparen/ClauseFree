//! The playable slice headless on the real game: builds the 1936 world with every country's starting army and the
//! province graph, then lets one division attack a neighbouring country and reports what happens day by day.
//!
//! ```text
//! cargo run --release -p sim --example skirmish -- [ATTACKER DEFENDER] [days] [seed]
//! ```
//!
//! Without tags it picks the first division (by id) that stands next to a province of another country holding a
//! division. Needs `HOI4_DIR`. Wall-clock timings are for the developer only.

use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use data::Tag;
use sim::army::DivisionId;
use sim::{Command, CommandKind, Issuer, Rules, Setup, Simulation, World, slice_systems};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let tags: Vec<Tag> = args.iter().filter_map(|a| Tag::parse(a)).collect();
    let numbers: Vec<u64> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let days = numbers.first().copied().unwrap_or(20);
    let seed = numbers.get(1).copied().unwrap_or(1936);
    let Ok(dir) = std::env::var("HOI4_DIR") else {
        eprintln!("set HOI4_DIR to the game directory");
        return ExitCode::FAILURE;
    };

    let loading = Instant::now();
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let (world, issues) = match World::from_database_reported(&db, &Setup { seed, start: None }) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("cannot build the start: {e}");
            return ExitCode::FAILURE;
        }
    };
    let map = match map::load_province_map(&vfs, &db.provinces) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("cannot read the province map: {e}");
            return ExitCode::FAILURE;
        }
    };
    let terrain = map::load_indexed_layer(&vfs, map::MapLayer::Terrain).ok();
    let (rules, rules_report) = Rules::from_game(&db, &map, terrain.as_ref());
    let edges: usize = rules.network.nodes.values().map(|n| n.edges.len()).sum();
    println!("loaded in {:.1?}", loading.elapsed());
    println!(
        "{} templates, {} divisions, {} left out; graph {} land provinces, {} edges; {:?}",
        world.templates.len(),
        world.divisions.len(),
        issues.len(),
        rules.network.nodes.len(),
        edges / 2,
        rules_report
    );
    for issue in issues.iter().take(10) {
        println!("  left out: {issue}");
    }
    if issues.len() > 10 {
        println!("  ... and {} more", issues.len() - 10);
    }

    // The attack: a division next to a foreign province that holds a division.
    let pick = world.divisions.iter().find_map(|(id, d)| {
        if tags.len() >= 2 && d.owner != tags[0] {
            return None;
        }
        let node = rules.network.nodes.get(&d.location)?;
        node.edges.iter().find_map(|e| {
            let controller = *world.province_control.get(&e.to)?;
            let wanted = if tags.len() >= 2 { controller == tags[1] } else { controller != d.owner };
            let defended = world.divisions.values().any(|o| o.location == e.to && o.owner == controller);
            (wanted && defended).then_some((*id, d.owner, controller, e.to))
        })
    });
    let Some((attacker, owner, enemy, target)) = pick else {
        eprintln!("no division stands next to a defended province of the other country");
        return ExitCode::FAILURE;
    };
    let name = |id: DivisionId, w: &World| {
        w.divisions.get(&id).map_or("(destroyed)".to_string(), |d| {
            format!(
                "{} {} in {} str {} org {} xp {}",
                d.owner.as_str(),
                d.name.as_deref().unwrap_or("?"),
                d.location.0,
                d.strength,
                d.organisation,
                d.experience
            )
        })
    };
    println!(
        "{} declares war on {}; {} attacks province {}",
        owner.as_str(),
        enemy.as_str(),
        name(attacker, &world),
        target.0
    );
    let stats = |w: &World, id: DivisionId| {
        w.divisions.get(&id).and_then(|d| w.templates.get(d.template.0 as usize)).map(|t| {
            let s = &t.stats;
            format!(
                "{} {:?}: soft {} hard {} def {} brk {} hp {} org {} recovery {} reliability {} speed {:?} width {} \
                 battalions {}",
                t.owner.as_str(),
                t.name,
                s.soft_attack,
                s.hard_attack,
                s.defense,
                s.breakthrough,
                s.hp,
                s.organisation,
                s.recovery,
                s.reliability,
                s.speed.map(|v| v.to_string()),
                s.combat_width,
                s.battalions.len()
            )
        })
    };
    println!("  attacker template {}", stats(&world, attacker).unwrap_or_default());
    let defenders: Vec<DivisionId> =
        world.divisions.iter().filter(|(_, d)| d.location == target).map(|(id, _)| *id).collect();
    for id in &defenders {
        println!("  defender {} template {}", id.0, stats(&world, *id).unwrap_or_default());
    }

    let mut sim = Simulation::with_rules(world, rules);
    for system in slice_systems() {
        sim.add_system(system);
    }
    let t = sim.world().time;
    let submit = |sim: &mut Simulation, kind| sim.submit(Command { tick: t.plus_hours(1), issuer: Issuer(0), kind });
    if submit(&mut sim, CommandKind::DeclareWar { attacker: owner, defender: enemy }).is_err()
        || submit(&mut sim, CommandKind::Move { division: attacker, target }).is_err()
    {
        eprintln!("cannot queue the orders");
        return ExitCode::FAILURE;
    }
    let running = Instant::now();
    for day in 1..=days {
        sim.run_days(1);
        let w = sim.world();
        let battle = w.battles.get(&target).map_or("no battle".to_string(), |b| {
            let front = b
                .front
                .map_or("no pair".to_string(), |f| format!("{} vs {}", name(f.attacker, w), name(f.defender, w)));
            format!("battle {} h, {} attackers, {} defenders: {front}", b.hours, b.attackers.len(), b.defenders.len())
        });
        println!(
            "day {day:>3} {}: {}; province {} held by {}",
            w.time,
            battle,
            target.0,
            w.province_control.get(&target).map_or("-", |c| c.as_str())
        );
    }
    for line in sim.log() {
        println!("command {:?}: {:?}", line.command.kind, line.outcome);
    }
    println!("attacker now: {}", name(attacker, sim.world()));
    for id in &defenders {
        println!("defender now: {}", name(*id, sim.world()));
    }
    println!("hash {:016x} ({:.1?} for {days} days)", sim.hash(), running.elapsed());
    ExitCode::SUCCESS
}
