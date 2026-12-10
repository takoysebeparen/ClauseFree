//! Production on the real game data: the defines are read, states start with the military factories of their
//! history, and a country can open a line for equipment its starting technologies enable. The numbers are not
//! measured in the game yet (see `docs/CANON.md`, "Production"). Needs `HOI4_DIR`; skipped without it.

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
}
