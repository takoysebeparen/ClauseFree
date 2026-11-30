//! Predictions for oracle O4 (`oracle/README.md`): green INF6 attacking green INF6 into provinces of different terrain,
//! one across a small river, with the best-fit rules (`Guesses::best_fit`) and the terrain modifier on the attack
//! only or also on the breakthrough (needs `HOI4_DIR`; prints only):
//!
//! ```text
//! cargo test -p sim --release --test land_combat_o4 -- --ignored --nocapture
//! ```

use std::path::Path;

use common::Fixed;
use data::oob::{DivisionTemplateDef, TemplateSlot};
use data::provinces::ProvinceId;
use sim::division::{EquipmentChoice, division};
use sim::land_combat::{CombatRules, Guesses, Setup, TacticChoice, Winner, battle_with, terrain_attack};
use sim::rng::Rng;

fn f(x: Fixed) -> f64 {
    x.raw() as f64 / Fixed::ONE.raw() as f64
}

#[test]
#[ignore = "prints predictions; run in release with --ignored"]
fn predictions_for_o4() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _r) = data::Database::load(&vfs, &data::LoadOptions::default());
    let rules = CombatRules::from_defines(&db.defines).unwrap_or_else(|e| panic!("{e}"));
    let choice: EquipmentChoice = [("infantry_equipment".to_string(), "infantry_equipment_1".to_string())].into();
    let slots: Vec<TemplateSlot> =
        (0..6).map(|i| TemplateSlot { sub_unit: "infantry".into(), x: i / 3, y: i % 3 }).collect();
    let template = DivisionTemplateDef { regiments: slots, ..Default::default() };
    let inf6 = division(&db.units, &db.equipment, &db.defines, &template, &choice).unwrap_or_else(|e| panic!("{e}"));
    let tac = |names: &[&str]| -> Vec<TacticChoice> {
        names
            .iter()
            .map(|n| {
                let t = db.combat_tactics.get(n).unwrap_or_else(|| panic!("no tactic {n}"));
                TacticChoice::from_tactic(t).unwrap_or_else(|| panic!("tactic {n} has no weight"))
            })
            .collect()
    };
    // (scenario, defender's province, small river on the border). The provinces are those of the O4 OOBs.
    let battles = [
        ("plains (O2)", 2056, false),
        ("forest", 12719, false),
        ("hills", 7963, false),
        ("jungle", 10803, false),
        ("desert", 4902, false),
        ("forest + river", 7972, true),
    ];
    for on_breakthrough in [true, false] {
        let g = Guesses { terrain_on_breakthrough: on_breakthrough, ..Guesses::best_fit() };
        println!("terrain and river on the breakthrough too: {on_breakthrough}");
        for (name, province, river) in battles {
            let def = db.provinces.get(ProvinceId(province)).unwrap_or_else(|| panic!("no province {province}"));
            let category = db.terrain.get(&def.terrain).unwrap_or_else(|| panic!("no terrain {}", def.terrain));
            let setup = Setup {
                attacker_tactics: tac(&["tactic_basic_attack", "tactic_shock", "tactic_planned_attack"]),
                defender_tactics: tac(&["tactic_basic_defend"]),
                terrain: terrain_attack(category),
                river: if river { rules.river_small } else { Fixed::ZERO },
                ..Setup::default()
            };
            let runs = 1000u64;
            let (mut h, mut ao, mut dorg, mut aw) = (0.0, 0.0, 0.0, 0);
            for i in 0..runs {
                let r = battle_with(&inf6, &inf6, &setup, &rules, &g, 24 * 365, &mut Rng::new(0x0A11_C0DE, i));
                h += f64::from(r.hours);
                ao += f(r.attacker.organisation);
                dorg += f(r.defender.organisation);
                if matches!(r.winner, Winner::Attacker) {
                    aw += 1;
                }
            }
            let k = runs as f64;
            println!(
                "  {name:<15} ({} {:+.2}, river {:+.1}): hours {:>5.0} attacker wins {aw:>4} att org {:>5.2} def org {:>5.2}",
                def.terrain,
                f(setup.terrain),
                f(setup.river),
                h / k,
                ao / k,
                dorg / k
            );
        }
    }
}
