//! Division statistics from real game data (needs `HOI4_DIR`, skipped otherwise).
//!
//! The six-infantry template is checked against numbers computed by hand from the files (our intent). Germany's
//! infantry template is checked against what the original's division designer showed (oracle scenario O3).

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

    // The template of oracle scenario O2 (oracle/mods/clausefree_oracle/history/units/CF_ORACLE_INF6_A.txt).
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

    // Germany's 1936 infantry template (history/units/GER_1936.txt): 9 infantry, engineer and artillery support,
    // compared with the game's division designer (oracle scenario O3, 2026-11-22, revision 8873ec77, game start).
    // The designer shows one decimal.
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
    assert_eq!(s.battalions.len(), 11);
    // The designer truncates to the decimals it shows (O3: piercing 4.4545... is shown as 4.4).
    let shown = |v: Fixed, game: &str| {
        let decimals = game.split_once('.').map_or(0, |(_, d)| d.len());
        let step = fixed(&format!("0.{}1", "0".repeat(decimals.saturating_sub(1))));
        let step = if decimals == 0 { Fixed::ONE } else { step };
        assert!(v >= fixed(game) && v < fixed(game) + step, "{v} is not shown as {game}");
    };
    shown(s.speed.unwrap_or(Fixed::ZERO), "4.0");
    shown(s.hp, "227.2");
    shown(s.organisation, "50.9");
    shown(s.recon, "0.0");
    shown(s.suppression, "13.5");
    shown(s.weight, "4.7");
    shown(s.supply_consumption, "0.72");
    shown(s.soft_attack, "70.0");
    shown(s.hard_attack, "11.0");
    shown(s.air_attack, "0.0");
    shown(s.defense, "227.7");
    shown(s.breakthrough, "36.5");
    shown(s.armor, "0.0");
    shown(s.initiative, "0");
    // Engineer `battalion_mult`: 2 + 9 infantry × 0.2.
    shown(s.entrenchment, "3.8");
    shown(s.combat_width, "18");
    shown(s.manpower, "9600");
    // 0.4 × 5 + 0.6 × 45 / 11 = 4.4545..., shown as 4.4.
    shown(s.piercing, "4.4");
    // Recovery rate: the average default_morale, (9 × 0.3 + 0.3 + 0.1) / 11 = 0.2818.
    shown(s.recovery, "0.28");
    // Average reliability: each battalion the mean of its equipment types (engineer: rifles 90%, support equipment
    // 80%: 85%), then the mean of the battalions: (9 × 0.9 + 0.85 + 0.8) / 11 = 88.64%.
    shown(s.reliability * Fixed::from_int(100), "88.6");

    // Oracle scenario O3b: one infantry battalion and artillery support (Germany, 1936.1.1). Piercing 4.7 shows the
    // average includes support companies (line battalions only would give 4.4).
    let one =
        DivisionTemplateDef { regiments: slots(&["infantry"]), support: slots(&["artillery"]), ..Default::default() };
    let s = division(&db.units, &db.equipment, &db.defines, &one, &equipment).unwrap_or_else(|e| panic!("{e}"));
    shown(s.speed.unwrap_or(Fixed::ZERO), "4.0");
    shown(s.hp, "25.2");
    shown(s.organisation, "30.0");
    shown(s.suppression, "1.5");
    shown(s.weight, "0.6");
    shown(s.supply_consumption, "0.22");
    shown(s.soft_attack, "19.0");
    shown(s.hard_attack, "2.0");
    shown(s.defense, "27.5");
    shown(s.breakthrough, "8.0");
    shown(s.armor, "0.0");
    shown(s.piercing, "4.7");
    shown(s.entrenchment, "0.0");
    shown(s.combat_width, "2");
    shown(s.manpower, "1300");
    shown(s.recovery, "0.20");
    shown(s.reliability * Fixed::from_int(100), "85.0");

    // Missing equipment is an error, not a panic.
    let none = EquipmentChoice::new();
    assert!(matches!(
        division(&db.units, &db.equipment, &db.defines, &inf6, &none),
        Err(DivisionError::NoEquipmentChosen { .. })
    ));
}
