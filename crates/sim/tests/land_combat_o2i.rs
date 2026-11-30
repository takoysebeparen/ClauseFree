//! Predictions for oracle O2i (`oracle/README.md`): INF6 against INF6 with experience on one side only, under the
//! two experience rules the variant sweep cannot tell apart (needs `HOI4_DIR`; prints only). Since 2026-11-30 a value
//! `experience_applies` leaves out follows the starting experience instead of staying green, so ".BD." no longer
//! prints the 24.7 recorded as the O2i prediction (it was made under the old meaning):
//!
//! ```text
//! cargo test -p sim --release --test land_combat_o2i -- --ignored --nocapture
//! ```

use std::path::Path;

use common::Fixed;
use data::oob::{DivisionTemplateDef, TemplateSlot};
use sim::division::{DivisionStats, EquipmentChoice, division};
use sim::land_combat::{CombatRules, Guesses, Scaling, Setup, TacticChoice, battle_with};
use sim::rng::Rng;

fn fixed(s: &str) -> Fixed {
    Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
}
fn f(x: Fixed) -> f64 {
    x.raw() as f64 / Fixed::ONE.raw() as f64
}

#[test]
#[ignore = "prints predictions; run in release with --ignored"]
fn predictions_for_o2i() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _r) = data::Database::load(&vfs, &data::LoadOptions::default());
    let rules = CombatRules::from_defines(&db.defines).unwrap_or_else(|e| panic!("{e}"));
    let choice: EquipmentChoice = [("infantry_equipment".to_string(), "infantry_equipment_1".to_string())].into();
    let inf = |n: u32| -> DivisionStats {
        let slots: Vec<TemplateSlot> =
            (0..n).map(|i| TemplateSlot { sub_unit: "infantry".into(), x: i / 3, y: i % 3 }).collect();
        let t = DivisionTemplateDef { regiments: slots, ..Default::default() };
        division(&db.units, &db.equipment, &db.defines, &t, &choice).unwrap_or_else(|e| panic!("{e}"))
    };
    let tac = |names: &[&str]| -> Vec<TacticChoice> {
        names
            .iter()
            .map(|n| {
                let t = db.combat_tactics.get(n).unwrap_or_else(|| panic!("no tactic {n}"));
                TacticChoice::from_tactic(t).unwrap_or_else(|| panic!("tactic {n} has no weight"))
            })
            .collect()
    };
    let base = Guesses {
        attacks_scale: Scaling::Product,
        defender_attacks_scale: Scaling::Linear,
        breakthrough_scale: Scaling::Product,
        defense_scale: Scaling::None,
        experience: fixed("0.75"),
        experience_gain: true,
        experience_rate: fixed("1.528"),
        ..Guesses::default().without_night()
    };
    // "ABDF": experience changes all four values; ".BD.": not the attacker's attacks (the best fit, CANON).
    for (rule, applies) in [("ABDF", [true; 4]), (".BD.", [false, true, true, false])] {
        let g = Guesses { experience_applies: applies, ..base.clone() };
        for (name, ax, dx) in [("6-6", "0", "0"), ("6T-6", "0.2", "0"), ("6-6T", "0", "0.2")] {
            let (a, d) = (inf(6), inf(6));
            let setup = Setup {
                attacker_tactics: tac(&["tactic_basic_attack", "tactic_shock", "tactic_planned_attack"]),
                defender_tactics: tac(&["tactic_basic_defend"]),
                attacker_experience: fixed(ax),
                defender_experience: fixed(dx),
                ..Setup::default()
            };
            let runs = 1000u64;
            let (mut h, mut ao, mut dorg, mut aw) = (0.0, 0.0, 0.0, 0);
            for i in 0..runs {
                let r = battle_with(&a, &d, &setup, &rules, &g, 24 * 365, &mut Rng::new(0x0A11_C0DE, i));
                h += f64::from(r.hours);
                ao += f(r.attacker.organisation);
                dorg += f(r.defender.organisation);
                if matches!(r.winner, sim::land_combat::Winner::Attacker) {
                    aw += 1;
                }
            }
            let k = runs as f64;
            println!(
                "{rule} {name:>5}: hours {:>5.0} attacker wins {aw:>4} att org {:>5.2} def org {:>5.2}",
                h / k,
                ao / k,
                dorg / k
            );
        }
    }
}
