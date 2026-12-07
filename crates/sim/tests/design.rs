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
fn shares_apply_to_the_type_value_and_additions_come_after() {
    let (eq, m, u) = synthetic();
    let stats = |name: &str, variant: Option<data::country_history::VariantDef>| {
        let mut d = default_design(&eq, name).unwrap_or_else(|e| panic!("{e}"));
        if let Some(v) = variant {
            d = resolve(&d, &v);
        }
        design_stats(&eq, &m, &u, &d).unwrap_or_else(|e| panic!("{e}"))
    };
    // The wiki's chassis table: 4 km/h with the default gasoline engine shows 5.1 = 4 × 1.15 + 0.5.
    assert_eq!(stats("chassis_0", None).number("maximum_speed"), Some(f("5.1")));
    assert_eq!(stats("chassis_1", None).number("maximum_speed"), Some(f("6.25")));
    // A cannon adds 10 soft attack, scaled by the chassis' `module_add_stats_multiplier` (−5%); speed −0.1.
    // Five engine levels add 0.5 km/h and take 5 × 1.5% of reliability.
    let v = data::country_history::VariantDef {
        name: Some("T".into()),
        equipment: "chassis_0".into(),
        modules: vec![("gun_slot".into(), "cannon".into())],
        upgrades: vec![("eng".into(), 5)],
        ..Default::default()
    };
    let s = stats("chassis_0", Some(v));
    assert_eq!(s.number("soft_attack"), Some(f("9.5")));
    assert_eq!(s.number("maximum_speed"), Some(f("5.5")));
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
