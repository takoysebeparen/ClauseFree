//! Oracle O7 (`oracle/README.md`) on the real game data: the division of the scenario (six infantry battalions with
//! Poland's 1936 rifle) and the provinces it stood in give the regain the game's tooltip showed. Needs `HOI4_DIR`;
//! skipped without it.

use std::path::Path;

use common::Fixed;
use data::oob::{DivisionTemplateDef, TemplateSlot};
use data::provinces::ProvinceId;
use sim::Rules;
use sim::division::{EquipmentChoice, division};
use sim::organisation::{Situation, hourly_regain};

fn f(s: &str) -> Fixed {
    Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
}

#[test]
fn oracle_o7_on_game_data() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let map = map::load_province_map(&vfs, &db.provinces).unwrap_or_else(|e| panic!("{e}"));
    let terrain = map::load_indexed_layer(&vfs, map::MapLayer::Terrain).ok();
    let (rules, report) = Rules::from_game(&db, &map, terrain.as_ref());
    assert_eq!(report.organisation, None);
    let org = rules.organisation.as_ref().unwrap_or_else(|| panic!("regain rules"));
    assert_eq!(rules.network.infrastructure_max, 5);

    // CF Oracle O7 INF6 with Poland's rifle (the game showed "Karabin wz.38M", infantry_equipment_1).
    let template = DivisionTemplateDef {
        name: "CF Oracle O7 INF6".into(),
        regiments: (0..6).map(|i| TemplateSlot { sub_unit: "infantry".into(), x: i / 3, y: i % 3 }).collect(),
        ..Default::default()
    };
    let choice: EquipmentChoice = [("infantry_equipment".to_string(), "infantry_equipment_1".to_string())].into();
    let stats = division(&db.units, &db.equipment, &db.defines, &template, &choice).unwrap_or_else(|e| panic!("{e}"));
    // The division details: organisation 60.0, recovery rate 0.30, average reliability 90.0%.
    assert_eq!(stats.organisation, f("60"));
    assert_eq!(stats.recovery, f("0.3"));
    assert_eq!(stats.reliability, f("0.9"));

    let at = |province: u32, organisation: &str, moving: bool| {
        let node = rules.network.nodes.get(&ProvinceId(province)).unwrap_or_else(|| panic!("province {province}"));
        let max = rules.network.infrastructure_max;
        let situation = Situation {
            organisation: f(organisation),
            maximum: stats.organisation,
            recovery: stats.recovery,
            reliability: stats.reliability,
            infrastructure: Some((max - node.infrastructure_gap, max)),
            moving,
        };
        hourly_regain(org, &situation)
    };
    // A in province 402 (state Poland, infrastructure 4) at 45/60.
    assert_eq!(at(402, "45", false), f("0.336"));
    // C in Kielce (infrastructure 3; province 417 of that state) at 9/60.
    assert_eq!(at(417, "9", false), f("0.606"));
    // B in province 6546 (Polesie, infrastructure 2) at 60/60, then marching.
    assert_eq!(at(6546, "60", false), f("0.126"));
    assert_eq!(at(6546, "60", true), f("0.045"));
}
