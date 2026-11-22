//! One-on-one land combat against oracle scenario O2 (needs `HOI4_DIR`, skipped otherwise).
//!
//! O2 (`docs/CANON.md`, "Land combat resolution"): `combat_analyzer` ran 6 infantry against 6 infantry on plains 100
//! times. This test runs the same pair many times with our rules and prints both. It asserts only what follows from
//! our own rules (determinism, bounds); agreement with the original is recorded in CANON, not asserted here, because
//! the rules are wiki-only and partly guessed.

use std::path::Path;

use common::Fixed;
use data::oob::{DivisionTemplateDef, TemplateSlot};
use sim::division::{DivisionStats, EquipmentChoice, division};
use sim::land_combat::{BattleResult, CombatRules, Guesses, Winner, battle};
use sim::rng::Rng;

const RUNS: u64 = 1000;
/// Long enough for any of these battles; `combat_analyzer` without a day limit runs "until done".
const MAX_HOURS: u32 = 24 * 365;

fn fixed(s: &str) -> Fixed {
    Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
}

struct Means {
    attacker_wins: u64,
    hours: Fixed,
    attacker_org: Fixed,
    attacker_manpower: Fixed,
    defender_org: Fixed,
    defender_manpower: Fixed,
}

fn means(stats: &DivisionStats, results: &[BattleResult]) -> Means {
    let n = Fixed::from_int(results.len() as i64);
    let avg = |f: &dyn Fn(&BattleResult) -> Fixed| {
        results.iter().fold(Fixed::ZERO, |acc, r| acc + f(r)).checked_div(n).unwrap_or(Fixed::ZERO)
    };
    // Manpower lost = share of strength lost × manpower (the strength lost already includes
    // `EQUIPMENT_COMBAT_LOSS_FACTOR`, see `CombatRules::strength_loss`).
    let manpower = |hp: Fixed| hp.checked_div(stats.hp).unwrap_or(Fixed::ZERO) * stats.manpower;
    Means {
        attacker_wins: results.iter().filter(|r| r.winner == Winner::Attacker).count() as u64,
        hours: avg(&|r| Fixed::from_int(i64::from(r.hours))),
        attacker_org: avg(&|r| r.attacker.organisation),
        attacker_manpower: avg(&|r| manpower(r.attacker.strength)),
        defender_org: avg(&|r| r.defender.organisation),
        defender_manpower: avg(&|r| manpower(r.defender.strength)),
    }
}

/// Standard deviation of one battle's value (population formula), in the same unit.
fn deviation(results: &[BattleResult], f: impl Fn(&BattleResult) -> Fixed) -> Fixed {
    let n = results.len() as i128;
    if n == 0 {
        return Fixed::ZERO;
    }
    let raw: Vec<i128> = results.iter().map(|r| i128::from(f(r).raw())).collect();
    let mean = raw.iter().sum::<i128>() / n;
    let variance = raw.iter().map(|x| (x - mean) * (x - mean)).sum::<i128>() / n;
    // Integer square root by Newton's method.
    let (mut x, mut y) = (variance, (variance + 1) / 2);
    while y < x {
        x = y;
        y = (x + variance / x.max(1)) / 2;
    }
    Fixed::from_raw(i64::try_from(x).unwrap_or(i64::MAX))
}

fn run(stats: &DivisionStats, rules: &CombatRules, guesses: &Guesses, max_hours: u32) -> Vec<BattleResult> {
    (0..RUNS)
        .map(|i| {
            let mut rng = Rng::new(0x0A11_C0DE, i);
            battle(stats, stats, rules, guesses, max_hours, &mut rng)
        })
        .collect()
}

#[test]
fn six_infantry_against_six_infantry_on_plains() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let rules = CombatRules::from_defines(&db.defines).unwrap_or_else(|e| panic!("{e}"));

    // The values of revision 8873ec77, read through the defines.
    assert_eq!((rules.str_dice, rules.org_dice), (2, 4));
    assert_eq!(rules.hit_with_defense, fixed("0.1"));
    assert_eq!(rules.hit_without_defense, fixed("0.4"));
    assert_eq!(rules.minimum_hours, 4);

    let choice: EquipmentChoice = [("infantry_equipment".to_string(), "infantry_equipment_1".to_string())].into();
    let infantry = |n: u32| {
        let slots: Vec<TemplateSlot> =
            (0..n).map(|i| TemplateSlot { sub_unit: "infantry".into(), x: i / 3, y: i % 3 }).collect();
        let template = DivisionTemplateDef { regiments: slots, ..Default::default() };
        division(&db.units, &db.equipment, &db.defines, &template, &choice).unwrap_or_else(|e| panic!("{e}"))
    };
    let stats = infantry(6);

    // Same seed, same battle.
    let once = |seed| battle(&stats, &stats, &rules, &Guesses::default(), MAX_HOURS, &mut Rng::new(seed, 0));
    assert_eq!(once(7), once(7));

    println!(
        "original, 1000 runs, attacker wins 0%: INF6 662 h, def org 20.79 mp 394; INF3 1158 h, def org 15.25 mp 290; \
         INF2 1527 h, def org 10.81 mp 205; INF1 2012 h, att org 40.07 mp 741, def org 7.57 mp 143; attacker org \
         59.07-59.10 manpower 1122-1123 in INF6, INF3, INF2"
    );
    for (label, guesses) in
        [("ours, night 19-6", Guesses::default()), ("ours, no night", Guesses::default().without_night())]
    {
        // Scenario O2d: n infantry battalions against the same (CF_ORACLE_INF<n>_A against _B).
        for n in [6, 3, 2, 1] {
            let stats = infantry(n);
            let results = run(&stats, &rules, &guesses, MAX_HOURS);
            for r in &results {
                assert!(r.attacker.organisation <= stats.organisation);
                assert!(r.defender.organisation <= stats.organisation);
                assert!(r.attacker.strength >= Fixed::ZERO && r.defender.strength >= Fixed::ZERO);
                assert_ne!(r.winner, Winner::None, "a battle did not end within {MAX_HOURS} hours");
            }
            let m = means(&stats, &results);
            println!(
                "{label}, INF{n}, {RUNS} runs: attacker wins {}/{RUNS}, {} h (deviation {} h), attacker org {} \
                 manpower {}, defender org {} (deviation {}) manpower {}",
                m.attacker_wins,
                m.hours,
                deviation(&results, |r| Fixed::from_int(i64::from(r.hours))),
                m.attacker_org,
                m.attacker_manpower,
                m.defender_org,
                deviation(&results, |r| r.defender.organisation),
                m.defender_manpower
            );
        }
        // Guess: `combat_analyzer` stops a battle after 84 days (the original's INF1 battles average 83 d 20 h with
        // the attacker still able to fight). Our INF1 battles cut there, for comparison.
        let stats = infantry(1);
        let m = means(&stats, &run(&stats, &rules, &guesses, 84 * 24));
        println!(
            "{label}, INF1 cut at 84 d: {} h, attacker org {} manpower {}, defender org {} manpower {}",
            m.hours, m.attacker_org, m.attacker_manpower, m.defender_org, m.defender_manpower
        );
    }
}
