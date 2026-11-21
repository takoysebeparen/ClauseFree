//! Division statistics from real game data (needs `HOI4_DIR`, skipped otherwise).
//!
//! The expected numbers are computed by hand from the files with the rules of `sim::division` (wiki-only); they show
//! the code does what we intend, not that the original agrees. Oracle scenario O3 checks the latter.

use std::path::Path;

use common::Fixed;
use data::oob::{DivisionTemplateDef, TemplateSlot};
use sim::division::{DivisionError, EquipmentChoice, division};

fn fixed(s: &str) -> Fixed {
    Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
}

fn slots(names: &[&str]) -> Vec<TemplateSlot> {
    names.iter().enumerate().map(|(i, n)| TemplateSlot { sub_unit: n.to_string(), x: 0, y: i as u32 }).collect()
}

fn choice(pairs: &[(&str, &str)]) -> EquipmentChoice {
    pairs.iter().map(|(a, e)| (a.to_string(), e.to_string())).collect()
}

#[test]
fn division_stats_from_game_data() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let equipment = choice(&[
        ("infantry_equipment", "infantry_equipment_1"),
        ("support_equipment", "support_equipment_1"),
        ("artillery_equipment", "artillery_equipment_1"),
    ]);

    // The template of oracle scenario O2 (oracle/mods/clausefree_oracle/history/units/CF_ORACLE_INF6.txt).
    let inf6 = DivisionTemplateDef { regiments: slots(&["infantry"; 6]), ..Default::default() };
    let s = division(&db.units, &db.equipment, &db.defines, &inf6, &equipment).unwrap_or_else(|e| panic!("{e}"));
    // infantry_equipment_1: soft 6, hard 1, defense 22, breakthrough 3, ap 4, speed 4 (archetype);
    // infantry: max_strength 25, max_organisation 60, combat_width 2, manpower 1000.
    assert_eq!(s.soft_attack, fixed("36"));
    assert_eq!(s.hard_attack, fixed("6"));
    assert_eq!(s.defense, fixed("132"));
    assert_eq!(s.breakthrough, fixed("18"));
    assert_eq!(s.piercing, fixed("4"));
    assert_eq!(s.armor, Fixed::ZERO);
    assert_eq!(s.hardness, Fixed::ZERO);
    assert_eq!(s.speed, Some(fixed("4")));
    assert_eq!(s.hp, fixed("150"));
    assert_eq!(s.organisation, fixed("60"));
    assert_eq!(s.combat_width, fixed("12"));
    assert_eq!(s.manpower, fixed("6000"));

    // Germany's 1936 infantry template (history/units/GER_1936.txt): 9 infantry, engineer and artillery support.
    // Printed for comparison with the game's division designer (oracle scenario O3).
    let ger = db
        .oobs
        .get("GER_1936")
        .and_then(|o| o.templates.iter().find(|t| !t.support.is_empty() && t.regiments.len() == 9))
        .unwrap_or_else(|| panic!("GER_1936 infantry template"));
    let s = division(&db.units, &db.equipment, &db.defines, ger, &equipment).unwrap_or_else(|e| panic!("{e}"));
    println!(
        "{}: soft {} hard {} air {} def {} brk {} pierce {} armor {} hard% {} speed {:?} hp {} org {} width {} \
         manpower {} supp {} recon {} entr {} init {} weight {} supply {}",
        ger.name,
        s.soft_attack,
        s.hard_attack,
        s.air_attack,
        s.defense,
        s.breakthrough,
        s.piercing,
        s.armor,
        s.hardness,
        s.speed.map(|v| v.to_string()),
        s.hp,
        s.organisation,
        s.combat_width,
        s.manpower,
        s.suppression,
        s.recon,
        s.entrenchment,
        s.initiative,
        s.weight,
        s.supply_consumption
    );
    // Support companies add no width and do not slow the division.
    assert_eq!(s.combat_width, fixed("18"));
    assert_eq!(s.battalions.len(), 11);

    // Missing equipment is an error, not a panic.
    let none = EquipmentChoice::new();
    assert!(matches!(
        division(&db.units, &db.equipment, &db.defines, &inf6, &none),
        Err(DivisionError::NoEquipmentChosen { .. })
    ));
}
