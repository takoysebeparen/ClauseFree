//! Equipment designs: the stat arithmetic of `sim::design` on small synthetic files (our intent, see `docs/CANON.md`,
//! "Equipment designs"), and the starting designs of the real game (needs `HOI4_DIR`).

use std::path::Path;

use common::Fixed;
use data::Report;
use data::equipment::{self, Equipment};
use data::modules::{self, Modules};
use data::source::Source;
use data::upgrades::{self, Upgrades};
use sim::design::{default_design, design_stats, resolve};

fn f(s: &str) -> Fixed {
    Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
}

fn synthetic() -> (Equipment, Modules, Upgrades) {
    let mut report = Report::default();
    let mut eq = Equipment::default();
    equipment::parse_file(
        &Source::from_text(
            "common/units/equipment/test.txt",
            r#"equipments = {
                chassis = {
                    year = 1922 is_archetype = yes
                    module_slots = {
                        engine_slot = { required = yes allowed_module_categories = { engine } }
                        gun_slot = { required = yes allowed_module_categories = { gun } }
                    }
                    default_modules = { engine_slot = gas gun_slot = empty }
                    upgrades = { eng }
                    maximum_speed = 4 reliability = 0.8 armor_value = 10
                }
                chassis_0 = {
                    year = 1922 archetype = chassis module_slots = inherit
                    module_add_stats_multiplier = { soft_attack = -0.05 }
                }
                chassis_1 = { year = 1934 archetype = chassis module_slots = inherit maximum_speed = 5 }
            }"#
            .to_string(),
        ),
        &mut report,
        &mut eq,
    );
    let mut m = Modules::default();
    modules::parse_file(
        &Source::from_text(
            "common/units/equipment/modules/test.txt",
            r#"equipment_modules = {
                gas = { category = engine add_stats = { maximum_speed = 0.5 } multiply_stats = { maximum_speed = 0.15 } }
                cannon = { category = gun add_stats = { soft_attack = 10 maximum_speed = -0.1 } }
            }"#
            .to_string(),
        ),
        &mut report,
        &mut m,
    );
    let mut u = Upgrades::default();
    upgrades::parse_file(
        &Source::from_text(
            "common/units/equipment/upgrades/test.txt",
            r#"upgrades = { eng = { max_level = 20 cost = land reliability = -0.015 add_stats = { maximum_speed = 0.1 } } }"#
                .to_string(),
        ),
        &mut report,
        &mut u,
    );
    (eq, m, u)
}

#[test]
fn shares_apply_to_the_sum_of_type_value_and_additions() {
    let (eq, m, u) = synthetic();
    let stats = |name: &str, variant: Option<data::country_history::VariantDef>| {
        let mut d = default_design(&eq, name).unwrap_or_else(|e| panic!("{e}"));
        if let Some(v) = variant {
            d = resolve(&d, &v);
        }
        design_stats(&eq, &m, &u, &d, &[]).unwrap_or_else(|e| panic!("{e}"))
    };
    // O6: shares multiply the type value plus every addition: (4 + 0.5) × 1.15 = 5.175 (the wiki's chassis table
    // shows 5.1: the game cuts digits, it does not round).
    assert_eq!(stats("chassis_0", None).number("maximum_speed"), Some(f("5.175")));
    assert_eq!(stats("chassis_1", None).number("maximum_speed"), Some(f("6.325")));
    // A cannon adds 10 soft attack, scaled by the chassis' `module_add_stats_multiplier` (−5%); speed −0.1.
    // Five engine levels add 0.5 km/h before the share: (4 + 0.5 − 0.1 + 0.5) × 1.15; and take 5 × 1.5% of reliability.
    let v = data::country_history::VariantDef {
        name: Some("T".into()),
        equipment: "chassis_0".into(),
        modules: vec![("gun_slot".into(), "cannon".into())],
        upgrades: vec![("eng".into(), 5)],
        ..Default::default()
    };
    let s = stats("chassis_0", Some(v));
    assert_eq!(s.number("soft_attack"), Some(f("9.5")));
    assert_eq!(s.number("maximum_speed"), Some(f("5.635")));
    assert_eq!(s.number("reliability"), Some(f("0.74")));
    assert_eq!(s.number("armor_value"), Some(f("10")));
}

#[test]
fn starting_designs_of_the_real_game() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let ger = data::Tag::parse("GER").unwrap_or_else(|| panic!("GER"));
    let army = sim::army::start_army(&db, &db.countries.by_tag.keys().copied().collect::<Vec<_>>());
    let issues: Vec<String> = army.issues.iter().map(|i| i.to_string()).collect();
    // Every design an order of battle names exists at the start (by its creator) and has stats.
    let missing: Vec<&String> =
        issues.iter().filter(|i| i.contains("was not created") || i.contains("default design")).collect();
    assert!(missing.is_empty(), "{missing:#?}");
    // Germany's Panzer-Division carries the Panzer I Ausf. A design of its order of battle.
    let panzer = army
        .templates
        .iter()
        .find(|t| t.owner == ger && t.name == "Panzer-Division")
        .unwrap_or_else(|| panic!("Panzer-Division"));
    println!("Panzer-Division: {:?}", panzer.stats.battalions.first().map(|b| (&b.sub_unit, b.soft_attack, b.speed)));
    assert!(panzer.stats.armor > Fixed::ZERO && panzer.stats.hardness > Fixed::ZERO);
    println!("{} divisions, {} left out", army.divisions.len(), army.issues.len());
}

/// Cuts `v` to `digits` decimals, as the game's screens do (O6: 7.965 km/h shows 7.9, 6.6375 shows 6.63).
fn shown(v: Fixed, digits: u32) -> String {
    let scale = 10i64.pow(digits);
    let cut = (v * Fixed::from_int(scale)).trunc();
    let (whole, frac) = (cut.div_euclid(scale), cut.rem_euclid(scale));
    if digits == 0 { whole.to_string() } else { format!("{whole}.{frac:0width$}", width = digits as usize) }
}

/// Oracle O6 (`oracle/README.md`): Germany's starting tank designs and its Panzer-Division as the game's tank and
/// division designers show them on 1 January 1936 (all DLC).
#[test]
fn oracle_o6_tank_designs() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let ger = data::Tag::parse("GER").unwrap_or_else(|| panic!("GER"));
    let has_dlc = |name: &str| db.dlc.iter().any(|d| d == name);
    let start = db.country_history.get(ger).and_then(|h| h.start(&has_dlc).ok()).unwrap_or_else(|| panic!("GER start"));
    let variant = |name: &str| {
        start.variants.iter().find(|v| v.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("{name}"))
    };
    let base = |equipment: &str| default_design(&db.equipment, equipment).unwrap_or_else(|e| panic!("{e}"));
    let panzer_1 = resolve(&base("light_tank_chassis_1"), variant("Panzer I Ausf. A"));
    // "Panzer II" is `parent_version = 1` of light_tank_chassis_2: "Panzer II Ausf. A".
    let ausf_a = resolve(&base("light_tank_chassis_2"), variant("Panzer II Ausf. A"));
    let panzer_2 = resolve(&ausf_a, variant("Panzer II"));
    let stats = |d| sim::design::design_stats_in(&db, d).unwrap_or_else(|e| panic!("{e}"));
    let (p1, p2) = (stats(&panzer_1), stats(&panzer_2));
    let n = |def: &data::equipment::EquipmentDef, key: &str| def.number(key).unwrap_or(Fixed::ZERO);
    let pct = |v: Fixed| shown(v * Fixed::from_int(100), 1);

    // Panzer I Ausf. A (no design team).
    assert_eq!(shown(n(&p1, "maximum_speed"), 1), "7.9");
    assert_eq!(pct(n(&p1, "reliability")), "86.4");
    assert_eq!(shown(n(&p1, "soft_attack"), 1), "8.0");
    assert_eq!(shown(n(&p1, "hard_attack"), 1), "2.0");
    assert_eq!(shown(n(&p1, "ap_attack"), 1), "6.0");
    assert_eq!(shown(n(&p1, "fuel_consumption"), 2), "2.25");
    assert_eq!(shown(n(&p1, "build_cost_ic"), 2), "5.64");
    // Panzer II (Daimler-Benz: −5% armour, defence and cost from its organization's initial trait).
    assert_eq!(shown(n(&p2, "maximum_speed"), 1), "8.6");
    assert_eq!(pct(n(&p2, "reliability")), "91.0");
    assert_eq!(shown(n(&p2, "soft_attack"), 1), "15.7");
    assert_eq!(shown(n(&p2, "hard_attack"), 1), "5.2");
    assert_eq!(shown(n(&p2, "ap_attack"), 1), "20.0");
    assert_eq!(pct(n(&p2, "hardness")), "80.0");
    assert_eq!(shown(n(&p2, "armor_value"), 1), "26.1");
    assert_eq!(shown(n(&p2, "defense"), 1), "2.3");
    assert_eq!(shown(n(&p2, "fuel_consumption"), 2), "2.15");
    assert_eq!(shown(n(&p2, "build_cost_ic"), 2), "6.63");
    // The tank designer shows the light tank battalion's breakthrough (the sub-unit's +15%): 18.1125 × 1.15.
    assert_eq!(shown(n(&p2, "breakthrough") * f("1.15"), 1), "20.8");

    // The division designer shows the Panzer-Division with Panzer II battalions.
    let equipment = sim::army::start_equipment(&db, &start.technologies);
    let mut choice = equipment.choice.clone();
    choice.insert("light_tank_chassis".into(), "Panzer II".into());
    let designs = sim::division::Designs::from([("Panzer II".to_string(), p2)]);
    let template = db
        .oobs
        .get("GER_1936_nsb")
        .and_then(|o| o.templates.iter().find(|t| t.name == "Panzer-Division"))
        .unwrap_or_else(|| panic!("Panzer-Division template"));
    let d = sim::division::division_with(&db.units, &db.equipment, &designs, &db.defines, template, &choice)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(d.speed.map(|s| shown(s, 1)), Some("8.6".into()));
    assert_eq!(shown(d.hp, 1), "72.6");
    assert_eq!(shown(d.organisation, 1), "22.2");
    assert_eq!(shown(d.soft_attack, 1), "92.9");
    assert_eq!(shown(d.hard_attack, 1), "25.1");
    assert_eq!(shown(d.defense, 1), "102.9");
    assert_eq!(shown(d.breakthrough, 1), "112.8");
    assert_eq!(shown(d.armor, 1), "17.4");
    assert_eq!(shown(d.piercing, 1), "14.7");
    assert_eq!(pct(d.hardness), "56.6");
    assert_eq!(shown(d.combat_width, 0), "12");
    // Also shown by O6, checked once organisation regain needed them (O7).
    assert_eq!(shown(d.recovery, 2), "0.27");
    assert_eq!(pct(d.reliability), "86.9");
}
