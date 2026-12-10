//! The playable slice on the real game data (needs `HOI4_DIR`, skipped otherwise): the starting armies, the province
//! graph, and a short war that must replay identically.

use std::path::Path;

use common::Fixed;
use sim::army::DivisionId;
use sim::{Command, CommandKind, Issuer, Rules, Setup, Simulation, World, slice_systems};

#[test]
fn slice_on_the_real_game() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let (world, issues) =
        World::from_database_reported(&db, &Setup { seed: 1, start: None }).unwrap_or_else(|e| panic!("{e}"));
    let map = map::load_province_map(&vfs, &db.provinces).unwrap_or_else(|e| panic!("{e}"));
    let terrain = map::load_indexed_layer(&vfs, map::MapLayer::Terrain).ok();
    let (rules, report) = Rules::from_game(&db, &map, terrain.as_ref());
    assert_eq!(report.combat, None);
    assert_eq!(report.movement, None);
    assert!(rules.combat.is_some() && rules.movement.is_some());
    assert!(report.network.terrain_bitmap, "path costs read terrain.bmp");
    // Occupation (oracle O9): Ethiopia's state 271 has 5 points in Addis Ababa (5010) and 1 in 8036.
    let state = data::states::StateId(271);
    let points: Vec<(u32, common::Fixed)> = rules.territory.provinces[&state]
        .iter()
        .filter_map(|p| rules.territory.victory_points.get(p).map(|v| (p.0, *v)))
        .collect();
    assert_eq!(points, [(5010, common::Fixed::from_int(5)), (8036, common::Fixed::ONE)]);
    assert_eq!(rules.territory.provinces.len(), db.states.by_id.len());

    // Oracle O5: edge lengths the game's saves gave; 7 of the 10 measured edges come out exact (the other three,
    // 10125-12097 4.63333, 7110-4164 3.2 and 4780-7800 8.66666, are not explained yet).
    let fx = |s: &str| common::Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"));
    for (a, b, game) in [
        (9804, 11785, "6.5"),
        (370, 9293, "6.5"),
        (6035, 6095, "6.5"),
        (9985, 10055, "5"),
        (12006, 1183, "3.5"),
        (10639, 12691, "14.16666"),
        (12540, 10661, "11.16666"),
    ] {
        let edge = rules
            .network
            .edge(data::provinces::ProvinceId(a), data::provinces::ProvinceId(b))
            .unwrap_or_else(|| panic!("{a}-{b} not neighbours"));
        assert_eq!(edge.cost, fx(game), "{a}-{b}");
    }
    println!(
        "{} divisions, {} templates, {} left out, {} land provinces in the graph; {:?}",
        world.divisions.len(),
        world.templates.len(),
        issues.len(),
        rules.network.nodes.len(),
        report.network
    );
    assert!(!world.divisions.is_empty());
    // Every country whose history sets an order of battle by DLC has an army (Germany chooses it inside `if` blocks).
    let ger = data::Tag::parse("GER").unwrap_or_else(|| panic!("GER"));
    assert!(world.divisions.values().any(|d| d.owner == ger), "Germany has divisions");
    // No order of battle depends on a trigger we cannot evaluate.
    assert!(issues.iter().all(|i| !i.reason.contains("cannot be evaluated")), "{issues:?}");

    // Every edge has its way back, at the same cost.
    let mut costs = Vec::new();
    for (from, node) in &rules.network.nodes {
        for e in &node.edges {
            let back = rules.network.edge(e.to, *from).unwrap_or_else(|| panic!("{} -> {} one way", from.0, e.to.0));
            assert_eq!(back.cost, e.cost);
            costs.push(e.cost);
        }
    }
    costs.sort();
    let median = costs.get(costs.len() / 2).copied().unwrap_or(Fixed::ZERO);
    assert!(rules.movement.is_some(), "movement rules");
    let four = Fixed::from_int(4);
    let per_hour = four.checked_div(Fixed::from_int(sim::movement::SPEED_DIVISOR)).unwrap_or(Fixed::ONE);
    println!("edge cost: median {median}; at 4 km/h {} hours", median.checked_div(per_hour).unwrap_or(Fixed::ZERO));

    // Every division stands on a province of the graph, controlled by someone.
    let off: Vec<_> = world
        .divisions
        .iter()
        .filter(|(_, d)| {
            !rules.network.nodes.contains_key(&d.location) || !world.province_control.contains_key(&d.location)
        })
        .map(|(id, d)| (id.0, d.owner.as_str().to_string(), d.location.0))
        .collect();
    assert!(off.is_empty(), "divisions off the graph: {off:?}");

    // A short war replays identically: the first division next to a defended foreign province attacks it.
    let (attacker, owner, enemy, target) = world
        .divisions
        .iter()
        .find_map(|(id, d)| {
            rules.network.nodes.get(&d.location)?.edges.iter().find_map(|e| {
                let c = *world.province_control.get(&e.to)?;
                let defended = world.divisions.values().any(|o| o.location == e.to && o.owner == c);
                (c != d.owner && defended).then_some((*id, d.owner, c, e.to))
            })
        })
        .unwrap_or_else(|| panic!("no division next to a defended foreign province"));
    let run = || {
        let mut sim = Simulation::with_rules(world.clone(), rules.clone());
        for system in slice_systems() {
            sim.add_system(system);
        }
        let tick = sim.world().time.plus_hours(1);
        for kind in [
            CommandKind::DeclareWar { attacker: owner, defender: enemy },
            CommandKind::Move { division: attacker, target },
        ] {
            sim.submit(Command { tick, issuer: Issuer(0), kind }).unwrap_or_else(|e| panic!("{e}"));
        }
        sim.run_hours(2);
        assert!(sim.world().battles.contains_key(&target), "the attack opens a battle");
        sim.run_days(10);
        (sim.hash(), sim.world().divisions.get(&DivisionId(attacker.0)).map(|d| d.organisation))
    };
    let first = run();
    assert_eq!(first, run());
    println!("after 10 days: hash {:016x}, attacker organisation {:?}", first.0, first.1.map(|o| o.to_string()));
}
