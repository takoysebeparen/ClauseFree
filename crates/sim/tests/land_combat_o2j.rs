//! Predictions for oracle O2j (`oracle/README.md`): INF6 against INF2 at "regular" experience, and a "regular" INF6
//! attacking a green INF6, under the experience rules the ten measured battles leave open (needs `HOI4_DIR`; prints
//! only):
//!
//! ```text
//! cargo test -p sim --release --test land_combat_o2j -- --ignored --nocapture
//! ```

use std::path::Path;

use common::Fixed;
use data::oob::{DivisionTemplateDef, TemplateSlot};
use sim::division::{DivisionStats, EquipmentChoice, division};
use sim::land_combat::{CombatRules, Guesses, Scaling, Setup, TacticChoice, Winner, battle_with};
use sim::rng::Rng;

fn fixed(s: &str) -> Fixed {
    Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
}
fn f(x: Fixed) -> f64 {
    x.raw() as f64 / Fixed::ONE.raw() as f64
}

#[test]
#[ignore = "prints predictions; run in release with --ignored"]
fn predictions_for_o2j() {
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
        defense_scale: Scaling::None,
        experience: fixed("0.75"),
        experience_gain: true,
        experience_rate: fixed("1.528"),
        ..Guesses::default().without_night()
    };
    // "ABDF": experience gained in the battle changes all four values (the default). ".BDF": it does not change the
    // attacker's attacks, which follow its starting experience only (best fit of the ten battles, CANON).
    let rules_to_test = [
        ("ABDF, breakthrough me", [true; 4], Scaling::Product),
        (".BDF, breakthrough me", [false, true, true, true], Scaling::Product),
        (".BDF, breakthrough e", [false, true, true, true], Scaling::Linear),
    ];
    // (name, attacker battalions, attacker experience, defender battalions, defender experience)
    let battles = [("6T-6 (O2i)", 6, "0.2", 6, "0"), ("6-2R", 6, "0", 2, "0.3"), ("6R-6", 6, "0.3", 6, "0")];
    for (rule, applies, breakthrough) in rules_to_test {
        let g = Guesses { experience_applies: applies, breakthrough_scale: breakthrough, ..base.clone() };
        for (name, an, ax, dn, dx) in battles {
            let (a, d) = (inf(an), inf(dn));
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
                if matches!(r.winner, Winner::Attacker) {
                    aw += 1;
                }
            }
            let k = runs as f64;
            println!(
                "{rule:<22} {name:>10}: hours {:>5.0} attacker wins {aw:>4} att org {:>5.2} def org {:>5.2}",
                h / k,
                ao / k,
                dorg / k
            );
        }
    }
}
