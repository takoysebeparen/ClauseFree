//! Rule variants of one-on-one land combat against all four sizes of oracle O2d at once (needs `HOI4_DIR`).
//!
//! Each variant changes one or more [`Guesses`] and is run 1000 times on INF6, INF3 and INF2 and, cut at 84 days,
//! on INF1. It is compared with the original's 1000-run means (`docs/CANON.md`, "Land combat resolution"). The test
//! only prints; which variant agrees is recorded in CANON. It is slow in a debug build, so it is ignored by default:
//!
//! ```text
//! cargo test -p sim --release --test land_combat_variants -- --ignored --nocapture
//! ```

use std::path::Path;

use common::Fixed;
use data::oob::{DivisionTemplateDef, TemplateSlot};
use sim::division::{DivisionStats, EquipmentChoice, division};
use sim::land_combat::{BattleResult, CombatRules, Counting, Guesses, Scaling, battle};
use sim::rng::Rng;

const RUNS: u64 = 1000;
const MAX_HOURS: u32 = 24 * 365;
/// Guess: `combat_analyzer` stops a battle after 84 days (see CANON).
const INF1_CUT: u32 = 84 * 24;

/// The original's 1000-run means (O2b, O2d).
struct Original {
    size: u32,
    hours: f64,
    attacker_org: f64,
    defender_org: f64,
}

const ORIGINAL: [Original; 4] = [
    Original { size: 6, hours: 662.0, attacker_org: 59.097, defender_org: 20.789 },
    Original { size: 3, hours: 1158.0, attacker_org: 59.074, defender_org: 15.251 },
    Original { size: 2, hours: 1527.0, attacker_org: 59.074, defender_org: 10.812 },
    Original { size: 1, hours: 2012.0, attacker_org: 40.069, defender_org: 7.575 },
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

fn variants() -> Vec<(&'static str, Guesses)> {
    let base = Guesses::default().without_night();
    let green = fixed("0.75");
    // Average of the default-phase tactics open to commanders without skill (`common/combat_tactics.txt`): the
    // attacker picks Attack (+5% attacker damage) or Shock (−25% defender damage) with equal weight 4, the defender
    // always Defend (+5% defender damage). Guess: the modifiers add, and the average stands for the 12-hour picks.
    let tactics = |g: Guesses| Guesses { attacker_damage: fixed("1.025"), defender_damage: fixed("0.925"), ..g };
    let green_of = |g: Guesses| Guesses { experience: green, ..g };
    vec![
        ("A  wiki rules, no night", base.clone()),
        ("B  wiki rules, night 19-6", Guesses::default()),
        ("C  A, night 6 h", base.clone().with_night_hours(6)),
        ("D  A, attacks not scaled by strength", Guesses { attacks_scale: Scaling::None, ..base.clone() }),
        ("E  A, attacks scaled linearly", Guesses { attacks_scale: Scaling::Linear, ..base.clone() }),
        ("F  A, expected values (no rounding, no dice)", Guesses { counting: Counting::Expected, ..base.clone() }),
        ("G  A, green -25%", green_of(base.clone())),
        ("H  A, tactics average", tactics(base.clone())),
        ("I  A, green, tactics", tactics(green_of(base.clone()))),
        ("J  I, night 19-6", tactics(green_of(Guesses::default()))),
        (
            "K  I, defenses scaled in steps",
            Guesses { defenses_scale: Scaling::Steps, ..tactics(green_of(base.clone())) },
        ),
        (
            "L  I, damage per hit also scaled in steps",
            Guesses { damage_scale: Scaling::Steps, ..tactics(green_of(base.clone())) },
        ),
        (
            "M  L, damage per hit / target strength",
            Guesses { damage_scale: Scaling::Steps, damage_taken_inverse: true, ..tactics(green_of(base.clone())) },
        ),
        (
            "N  I, damage per hit / target strength",
            Guesses { damage_taken_inverse: true, ..tactics(green_of(base.clone())) },
        ),
        (
            "O  M, stop at 0.9 organisation",
            Guesses {
                damage_scale: Scaling::Steps,
                damage_taken_inverse: true,
                stop_at_org: fixed("0.9"),
                ..tactics(green_of(base.clone()))
            },
        ),
        (
            "P  fitted (mean-field best: expected values, M, damage x1.1 / x1.2)",
            Guesses {
                counting: Counting::Expected,
                damage_scale: Scaling::Steps,
                damage_taken_inverse: true,
                experience: green,
                attacker_damage: fixed("1.1"),
                defender_damage: fixed("1.2"),
                ..base.clone()
            },
        ),
    ]
}

#[test]
#[ignore = "slow; run in release with --ignored"]
fn rule_variants_against_all_four_sizes() {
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

    println!("relative error ours/original - 1: duration (INF1: attacker org) | defender org; score = sum of squares");
    let mut scored = Vec::new();
    for (name, guesses) in variants() {
        let mut score = 0.0;
        let mut cells = Vec::new();
        for o in &ORIGINAL {
            let stats = infantry(o.size);
            let cap = if o.size == 1 { INF1_CUT } else { MAX_HOURS };
            let results: Vec<BattleResult> = (0..RUNS)
                .map(|i| battle(&stats, &stats, &rules, &guesses, cap, &mut Rng::new(0x0A11_C0DE, i)))
                .collect();
            let hours = mean(&results, |r| f64::from(r.hours));
            let att_org = mean(&results, |r| to_f64(r.attacker.organisation));
            let def_org = mean(&results, |r| to_f64(r.defender.organisation));
            let first = if o.size == 1 { att_org / o.attacker_org - 1.0 } else { hours / o.hours - 1.0 };
            let second = def_org / o.defender_org - 1.0;
            score += first * first + second * second;
            cells.push(format!(
                "INF{} {:>5.0} h {:>5.1} {:>5.2} ({:+.0}% {:+.0}%)",
                o.size,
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
    println!("ranking:");
    for (score, name) in scored {
        println!("  {score:.4}  {name}");
    }
}
