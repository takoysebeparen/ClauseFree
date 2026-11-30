//! Rule variants of one-on-one land combat against all twelve `combat_analyzer` battles measured so far (needs
//! `HOI4_DIR`).
//!
//! The battles: the same infantry division of 6, 3, 2 and 1 battalions on both sides (oracle O2b, O2d), INF6 against
//! INF2 both ways (O2e), INF6 against INF6 at half equipment both ways (O2f), and INF6 trained
//! (`start_experience_factor = 0.2`) against green INF6 both ways (O2i), INF6 against a "regular" INF2 and a "regular"
//! INF6 against INF6 (O2j). Each variant is run 1000 times on
//! each battle and compared with the original's 1000-run means (`docs/CANON.md`, "Land combat resolution"). The test
//! only prints; which variant agrees is recorded in CANON. It is slow in a debug build, so it is ignored by default:
//!
//! ```text
//! cargo test -p sim --release --test land_combat_variants -- --ignored --nocapture
//! ```

use std::path::Path;

use common::Fixed;
use data::oob::{DivisionTemplateDef, TemplateSlot};
use sim::division::{DivisionStats, EquipmentChoice, division};
use sim::land_combat::{BattleResult, CombatRules, Guesses, Scaling, Setup, TacticChoice, battle_with};
use sim::rng::Rng;

const RUNS: u64 = 1000;
const MAX_HOURS: u32 = 24 * 365;
/// Guess: `combat_analyzer` stops a battle after 84 days (see CANON).
const INF1_CUT: u32 = 84 * 24;

/// One battle of the original: sizes (battalions) and starting equipment of both sides, and its 1000-run means.
struct Original {
    name: &'static str,
    attacker: (u32, &'static str),
    defender: (u32, &'static str),
    /// Starting experience (`start_experience_factor`) of the attacker and the defender.
    experience: (&'static str, &'static str),
    hours: f64,
    attacker_org: f64,
    defender_org: f64,
}

const ORIGINAL: [Original; 12] = [
    Original {
        name: "6-6",
        attacker: (6, "1"),
        defender: (6, "1"),
        experience: ("0", "0"),
        hours: 662.0,
        attacker_org: 59.097,
        defender_org: 20.789,
    },
    Original {
        name: "3-3",
        attacker: (3, "1"),
        defender: (3, "1"),
        experience: ("0", "0"),
        hours: 1158.0,
        attacker_org: 59.074,
        defender_org: 15.251,
    },
    Original {
        name: "2-2",
        attacker: (2, "1"),
        defender: (2, "1"),
        experience: ("0", "0"),
        hours: 1527.0,
        attacker_org: 59.074,
        defender_org: 10.812,
    },
    Original {
        name: "1-1",
        attacker: (1, "1"),
        defender: (1, "1"),
        experience: ("0", "0"),
        hours: 2012.0,
        attacker_org: 40.069,
        defender_org: 7.575,
    },
    Original {
        name: "6-2",
        attacker: (6, "1"),
        defender: (2, "1"),
        experience: ("0", "0"),
        hours: 1689.0,
        attacker_org: 16.486,
        defender_org: 59.090,
    },
    Original {
        name: "2-6",
        attacker: (2, "1"),
        defender: (6, "1"),
        experience: ("0", "0"),
        hours: 477.0,
        attacker_org: 59.113,
        defender_org: 3.468,
    },
    Original {
        name: "6H-6",
        attacker: (6, "0.5"),
        defender: (6, "1"),
        experience: ("0", "0"),
        hours: 523.0,
        attacker_org: 59.112,
        defender_org: 8.210,
    },
    Original {
        name: "6-6H",
        attacker: (6, "1"),
        defender: (6, "0.5"),
        experience: ("0", "0"),
        hours: 1852.0,
        attacker_org: 48.703,
        defender_org: 59.071,
    },
    Original {
        name: "6T-6",
        attacker: (6, "1"),
        defender: (6, "1"),
        experience: ("0.2", "0"),
        hours: 988.0,
        attacker_org: 59.073,
        defender_org: 41.187,
    },
    Original {
        name: "6-6T",
        attacker: (6, "1"),
        defender: (6, "1"),
        experience: ("0", "0.2"),
        hours: 451.0,
        attacker_org: 59.122,
        defender_org: 14.169,
    },
    Original {
        name: "6-2R",
        attacker: (6, "1"),
        defender: (2, "1"),
        experience: ("0", "0.3"),
        hours: 1825.0,
        attacker_org: 36.692,
        defender_org: 59.079,
    },
    Original {
        name: "6R-6",
        attacker: (6, "1"),
        defender: (6, "1"),
        experience: ("0.3", "0"),
        hours: 1114.0,
        attacker_org: 54.809,
        defender_org: 58.698,
    },
];

fn fixed(s: &str) -> Fixed {
    Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
}

fn to_f64(x: Fixed) -> f64 {
    x.raw() as f64 / Fixed::ONE.raw() as f64
}

fn mean(results: &[BattleResult], f: impl Fn(&BattleResult) -> f64) -> f64 {
    results.iter().map(f).sum::<f64>() / results.len().max(1) as f64
}

fn scaling_name(s: Scaling) -> &'static str {
    match s {
        Scaling::None => "-",
        Scaling::Linear => "e",
        Scaling::Steps => "e10",
        Scaling::Product => "me",
        Scaling::Initial => "e0",
        Scaling::StrengthSteps => "m10",
    }
}

/// The variants: the wiki's rules as before, then, all with experience −25%, the observed tactics and no night
/// (oracle O2g), every combination of how the attacker's and the defender's attacks, the attacker's breakthrough
/// and the defender's defense follow strength.
fn variants() -> Vec<(String, Guesses, bool)> {
    let wiki = Guesses::default().without_night();
    let mut out = vec![("wiki rules, no tactics, no experience".to_string(), wiki.clone(), false)];
    let observed = Guesses { experience: fixed("0.75"), ..wiki };
    for attacks in [Scaling::Steps, Scaling::Linear, Scaling::Product] {
        for answer in [Scaling::Steps, Scaling::Linear, Scaling::Product] {
            for breakthrough in [Scaling::None, Scaling::Linear, Scaling::Product] {
                for defense in [Scaling::None, Scaling::Linear] {
                    let name = format!(
                        "attacks {} | defender attacks {} | breakthrough {} | defense {}",
                        scaling_name(attacks),
                        scaling_name(answer),
                        scaling_name(breakthrough),
                        scaling_name(defense)
                    );
                    let g = Guesses {
                        attacks_scale: attacks,
                        defender_attacks_scale: answer,
                        breakthrough_scale: breakthrough,
                        defense_scale: defense,
                        ..observed.clone()
                    };
                    out.push((name, g, true));
                }
            }
        }
    }
    // Experience gained in battle (`UNIT_EXPERIENCE_PER_COMBAT_HOUR`, `UNIT_EXP_LEVELS`): both sides start green and
    // become trained after about 1000 hours; optionally strength lost takes experience with it. Defense not scaled
    // (scaling it was always worse above).
    for (mode, lost, by_enemy) in [
        ("xp gain", false, false),
        ("xp gain, lost with strength", true, false),
        ("xp gain x enemy/own strength", false, true),
    ] {
        for attacks in [Scaling::Steps, Scaling::Linear, Scaling::Product] {
            for answer in [Scaling::Steps, Scaling::Linear, Scaling::Product] {
                for breakthrough in [Scaling::None, Scaling::Linear, Scaling::Product] {
                    let name = format!(
                        "{mode} | attacks {} | defender attacks {} | breakthrough {} | defense -",
                        scaling_name(attacks),
                        scaling_name(answer),
                        scaling_name(breakthrough),
                    );
                    let g = Guesses {
                        attacks_scale: attacks,
                        defender_attacks_scale: answer,
                        breakthrough_scale: breakthrough,
                        defense_scale: Scaling::None,
                        experience_gain: true,
                        experience_lost_with_strength: lost,
                        experience_by_enemy_strength: by_enemy,
                        ..observed.clone()
                    };
                    out.push((name, g, true));
                }
            }
        }
    }
    // Measured experience rate (oracles O2h and O2h2: both sides trained at hour 655, INF2–INF2 and INF6–INF2 alike:
    // 1.528 × `UNIT_EXPERIENCE_PER_COMBAT_HOUR`), every scaling of attacks and breakthrough, defense not scaled.
    for attacks in [Scaling::Steps, Scaling::Linear, Scaling::Product] {
        for answer in [Scaling::Steps, Scaling::Linear, Scaling::Product] {
            for breakthrough in [Scaling::None, Scaling::Linear, Scaling::Product] {
                let name = format!(
                    "xp measured x1.528 | attacks {} | defender attacks {} | breakthrough {} | defense -",
                    scaling_name(attacks),
                    scaling_name(answer),
                    scaling_name(breakthrough),
                );
                let g = Guesses {
                    attacks_scale: attacks,
                    defender_attacks_scale: answer,
                    breakthrough_scale: breakthrough,
                    defense_scale: Scaling::None,
                    experience_gain: true,
                    experience_rate: fixed("1.528"),
                    ..observed.clone()
                };
                out.push((name, g, true));
            }
        }
    }
    // The wiki's text taken literally ("Land battle", read again 2026-11-29): attacks, defense and breakthrough come
    // from the stats the division entered the battle with and do not change during it; only the damage per hit
    // falls with strength, in steps of 10%. Then each part varied on its own.
    let strict = Guesses {
        attacks_scale: Scaling::Initial,
        defender_attacks_scale: Scaling::Initial,
        breakthrough_scale: Scaling::Initial,
        defense_scale: Scaling::Initial,
        damage_scale: Scaling::StrengthSteps,
        ..observed.clone()
    };
    let xp = |g: &Guesses| Guesses { experience_gain: true, experience_rate: fixed("1.528"), ..g.clone() };
    for damage in [Scaling::StrengthSteps, Scaling::Product, Scaling::Linear, Scaling::None] {
        for defense in [Scaling::Initial, Scaling::None] {
            let g = Guesses { damage_scale: damage, defense_scale: defense, ..strict.clone() };
            let name = format!("strict | damage {} | defense {}", scaling_name(damage), scaling_name(defense));
            out.push((format!("{name} | xp -25%"), g.clone(), true));
            out.push((format!("{name} | xp measured"), xp(&g), true));
        }
    }
    // Where experience gained in the battle acts: each subset of (attacker's attacks, attacker's breakthrough,
    // defender's attacks, defender's defense); a value left out follows the starting experience only. With the best
    // scaling so far, and with the breakthrough following the equipment share alone.
    for breakthrough in [Scaling::Product, Scaling::Linear] {
        for mask in 0u32..16 {
            let applies = [mask & 1 != 0, mask & 2 != 0, mask & 4 != 0, mask & 8 != 0];
            let label: String =
                ["A", "B", "D", "F"].iter().zip(applies).map(|(l, on)| if on { *l } else { "." }).collect();
            let g = Guesses {
                attacks_scale: Scaling::Product,
                defender_attacks_scale: Scaling::Linear,
                breakthrough_scale: breakthrough,
                defense_scale: Scaling::None,
                experience_gain: true,
                experience_rate: fixed("1.528"),
                experience_applies: applies,
                ..observed.clone()
            };
            let name = format!(
                "xp applies {label} | attacks me | defender attacks e | breakthrough {}",
                scaling_name(breakthrough)
            );
            out.push((name, g, true));
        }
    }
    // Faster experience (oracle O2h, first run: trained between 481 and 732 hours): the best scaling only.
    for rate in ["1.4", "1.5", "1.7", "2"] {
        for by_enemy in [false, true] {
            let name = format!(
                "xp rate x{rate}{} | attacks me | defender attacks e | breakthrough me | defense -",
                if by_enemy { " x enemy/own strength" } else { "" }
            );
            let g = Guesses {
                attacks_scale: Scaling::Product,
                defender_attacks_scale: Scaling::Linear,
                breakthrough_scale: Scaling::Product,
                defense_scale: Scaling::None,
                experience_gain: true,
                experience_by_enemy_strength: by_enemy,
                experience_rate: fixed(rate),
                ..observed.clone()
            };
            out.push((name, g, true));
        }
    }
    out
}

#[test]
#[ignore = "slow; run in release with --ignored"]
fn rule_variants_against_all_measured_battles() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let rules = CombatRules::from_defines(&db.defines).unwrap_or_else(|e| panic!("{e}"));
    let choice: EquipmentChoice = [("infantry_equipment".to_string(), "infantry_equipment_1".to_string())].into();
    let infantry = |n: u32| -> DivisionStats {
        let slots: Vec<TemplateSlot> =
            (0..n).map(|i| TemplateSlot { sub_unit: "infantry".into(), x: i / 3, y: i % 3 }).collect();
        let template = DivisionTemplateDef { regiments: slots, ..Default::default() };
        division(&db.units, &db.equipment, &db.defines, &template, &choice).unwrap_or_else(|e| panic!("{e}"))
    };
    // The tactics either side could pick in these battles (`common/combat_tactics.txt`, standard phase, no
    // commanders so no skill advantage, no artillery, no reserves): the attacker Attack, Shock and, from the grand
    // doctrine `grand_battleplan` that both ENG and FRA start with (`history/countries`), Planned Attack; the defender
    // Defend. O2g showed Planned Attack, Shock and Defend picked.
    let tactics = |names: &[&str]| -> Vec<TacticChoice> {
        names
            .iter()
            .map(|n| {
                let t = db.combat_tactics.get(n).unwrap_or_else(|| panic!("no tactic {n}"));
                TacticChoice::from_tactic(t).unwrap_or_else(|| panic!("tactic {n} has no weight"))
            })
            .collect()
    };
    let attacker_tactics = tactics(&["tactic_basic_attack", "tactic_shock", "tactic_planned_attack"]);
    let defender_tactics = tactics(&["tactic_basic_defend"]);

    println!(
        "relative error ours/original - 1, per battle: duration (INF1: attacker org) | the loser's opponent's org"
    );
    let mut scored = Vec::new();
    // `VARIANTS=<text>` runs only the variants whose name contains the text.
    let only = std::env::var("VARIANTS").unwrap_or_default();
    for (name, guesses, with_tactics) in variants().into_iter().filter(|v| v.0.contains(only.as_str())) {
        let mut score = 0.0;
        let mut cells = Vec::new();
        for o in &ORIGINAL {
            let attacker = infantry(o.attacker.0);
            let defender = infantry(o.defender.0);
            let setup = Setup {
                attacker_equipment: fixed(o.attacker.1),
                defender_equipment: fixed(o.defender.1),
                attacker_experience: fixed(o.experience.0),
                defender_experience: fixed(o.experience.1),
                attacker_tactics: if with_tactics { attacker_tactics.clone() } else { Vec::new() },
                defender_tactics: if with_tactics { defender_tactics.clone() } else { Vec::new() },
                ..Setup::default()
            };
            let capped = o.name == "1-1";
            let cap = if capped { INF1_CUT } else { MAX_HOURS };
            let results: Vec<BattleResult> = (0..RUNS)
                .map(|i| {
                    battle_with(&attacker, &defender, &setup, &rules, &guesses, cap, &mut Rng::new(0x0A11_C0DE, i))
                })
                .collect();
            let hours = mean(&results, |r| f64::from(r.hours));
            let att_org = mean(&results, |r| to_f64(r.attacker.organisation));
            let def_org = mean(&results, |r| to_f64(r.defender.organisation));
            let first = if capped { att_org / o.attacker_org - 1.0 } else { hours / o.hours - 1.0 };
            // The side that did not break: its organisation loss is the informative number.
            let second = if o.defender_org > o.attacker_org {
                att_org / o.attacker_org - 1.0
            } else {
                def_org / o.defender_org - 1.0
            };
            score += first * first + second * second;
            cells.push(format!(
                "{} {:>4.0}h {:>4.1}/{:>4.1} ({:+.0}% {:+.0}%)",
                o.name,
                hours,
                att_org,
                def_org,
                first * 100.0,
                second * 100.0
            ));
        }
        println!("{score:.4}  {name}\n        {}", cells.join(" | "));
        scored.push((score, name));
    }
    scored.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!("ranking (best 10):");
    for (score, name) in scored.iter().take(10) {
        println!("  {score:.4}  {name}");
    }
}
