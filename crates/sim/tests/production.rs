//! Production on the real game data: the defines are read, states start with the military factories of their
//! history, a country can open a line for equipment its starting technologies enable, and the orders of battle open
//! their starting lines (oracle O8, `docs/CANON.md`, "Production"). Needs `HOI4_DIR`; skipped without it.

use std::path::Path;

use common::Fixed;
use data::Tag;
use data::states::StateId;
use sim::production::{CannotProduce, CountryProduction, Line, available_factories};
use sim::{Rules, Setup, World};

fn f(s: &str) -> Fixed {
    Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
}

fn tag(s: &str) -> Tag {
    Tag::parse(s).unwrap_or_else(|| panic!("tag {s}"))
}

#[test]
fn production_on_game_data() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let map = map::load_province_map(&vfs, &db.provinces).unwrap_or_else(|e| panic!("{e}"));
    let terrain = map::load_indexed_layer(&vfs, map::MapLayer::Terrain).ok();
    let (rules, report) = Rules::from_game(&db, &map, terrain.as_ref());
    assert_eq!(report.production, None);
    let p = rules.production.as_ref().unwrap_or_else(|| panic!("production rules"));
    assert_eq!(
        (p.factory_output, p.start_efficiency, p.max_efficiency, p.growth, p.unused_loss, p.max_per_line),
        (f("4.5"), f("10"), f("50"), f("0.001"), f("1"), 150)
    );
    assert_eq!(p.factory_buildings, ["arms_factory"], "the building with military_production");

    // infantry_equipment_1: build_cost_ic 0.50, enabled by infantry_weapons1.
    let rifle = &p.equipment["infantry_equipment_1"];
    assert_eq!(rifle.cost, f("0.5"));
    assert!(rifle.technologies.iter().any(|t| t == "infantry_weapons1"));
    // Not made by military factories: an archetype, a ship (dockyards), a tank chassis (needs a design).
    for name in ["infantry_equipment", "convoy_1", "light_tank_chassis_1"] {
        assert!(db.equipment.get(name).is_some(), "{name} exists");
        assert!(!p.equipment.contains_key(name), "{name}");
    }

    let world = World::from_database(&db, &Setup::default()).unwrap_or_else(|e| panic!("{e}"));
    // 64-Brandenburg: `arms_factory = 5` at the start (10 only in its 1939 block).
    assert_eq!(world.military_factories.get(&StateId(64)), Some(&5));
    let available = available_factories(&world);
    assert!(available.get(&tag("GER")).is_some_and(|n| *n > 0));
    // Our count from the files; the game's production screen has not been read yet.
    assert_eq!((available.get(&tag("GER")), available.get(&tag("POL"))), (Some(&28), Some(&11)));

    let pol = &world.research[&tag("POL")];
    let known = |t: &str| pol.known.contains(t);
    assert_eq!(CountryProduction::can_produce(p, &known, "infantry_equipment_1"), Ok(()));
    let late = CountryProduction::can_produce(p, &known, "infantry_equipment_2");
    assert_eq!(late, Err(CannotProduce::NotEnabled));

    // Ten factories on rifles for one day: 4.5 × (10 × 10%) = 4.5 of cost, nine rifles.
    let mut c = CountryProduction { lines: vec![Line::new(p, "infantry_equipment_1", 10)], ..Default::default() };
    c.day(p, 10);
    assert_eq!(c.stockpile["infantry_equipment_1"], 9);

    // Starting lines (oracle O8, the start save): Germany's land order of battle `GER_1936_nsb` opens five lines and
    // its air one `GER_1936_air_bba` three; the game showed all eight. We leave out the four designs (Panzer II and
    // three planes).
    let summary = |t: &str| -> Vec<(String, i64)> {
        world.production[&tag(t)].lines.iter().map(|l| (l.equipment.clone(), l.factories)).collect()
    };
    let owned = |v: &[(&str, i64)]| -> Vec<(String, i64)> { v.iter().map(|(e, n)| (e.to_string(), *n)).collect() };
    assert_eq!(
        summary("GER"),
        owned(&[
            ("infantry_equipment_1", 10),
            ("support_equipment_1", 2),
            ("artillery_equipment_1", 1),
            ("motorized_equipment_1", 2)
        ])
    );
    let (_, issues) = sim::production::start_production(&db, p, &world.countries);
    // Ship lines of the naval order of battle (dockyards) are listed too.
    let ger: Vec<&str> = issues
        .iter()
        .filter(|i| i.country == tag("GER") && !i.oob.contains("naval"))
        .map(|i| i.equipment.as_str())
        .collect();
    assert_eq!(
        ger,
        ["light_tank_chassis_2", "small_plane_airframe_1", "small_plane_cas_airframe_1", "medium_plane_airframe_1"]
    );
    assert!(issues.iter().filter(|i| i.country == tag("GER")).all(|i| i.reason.starts_with("a design")));
    // After the start day: 0.1 × 0.5 + 4.5 × (10 × 50%) = 22.55: 45 rifles, 0.05 left (the game, with Germany's
    // modifiers: 0.465 left of 26.465). Used slots grow (cap 50 reached), the others lose a point.
    let ger = &world.production[&tag("GER")];
    assert_eq!(ger.stockpile.get("infantry_equipment_1"), Some(&45));
    assert_eq!(ger.lines[0].progress, f("0.05"));
    assert_eq!((ger.lines[0].efficiency[9], ger.lines[0].efficiency[10]), (f("50"), f("49")));
    // Poland: `efficiency = 100` starts at the cap; 0.2 × 0.5 + 4.5 × (2 × 50%) = 4.6: 9 rifles, 0.1 left.
    assert_eq!(summary("POL"), owned(&[("infantry_equipment_1", 2), ("support_equipment_1", 1)]));
    let pol = &world.production[&tag("POL")];
    assert_eq!((pol.stockpile.get("infantry_equipment_1"), pol.lines[0].progress), (Some(&9), f("0.1")));
    let lines: usize = world.production.values().map(|c| c.lines.len()).sum();
    println!(
        "{lines} starting lines; left out: {} designs, {} limited, {} not made by military factories, {} other",
        issues.iter().filter(|i| i.reason.starts_with("a design")).count(),
        issues.iter().filter(|i| i.reason.starts_with("a limited")).count(),
        issues.iter().filter(|i| i.reason.starts_with("military")).count(),
        issues
            .iter()
            .filter(|i| !["a design", "a limited", "military"].iter().any(|p| i.reason.starts_with(p)))
            .count()
    );
}
