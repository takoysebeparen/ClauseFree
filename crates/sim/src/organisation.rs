//! Organisation regained every hour outside battle, and the smaller regain while marching (milestone M8).
//!
//! **Measured** by oracle O7 (`oracle/README.md`, `docs/CANON.md` "Organisation regain"): the game's own tooltip on a
//! division's organisation bar ("Hourly Recovery") lists the terms, and hourly readings of the organisation of three
//! test divisions over about 120 hours follow them exactly. A division not in battle gains each hour
//!
//! ```text
//! recovery × (1 + infrastructure + reliability + moving + low + high)
//! ```
//!
//! - `recovery`: the division's recovery rate, the average `default_morale` of its battalions
//!   ([`crate::division::DivisionStats::recovery`]);
//! - `infrastructure`: `INFRA_ORG_IMPACT × (level / maximum − 1/2)` for the infrastructure of the state the division
//!   stands in (seen: level 2 −5%, 3 +5%, 4 +15% with a maximum of 5);
//! - `reliability`: `RELIABILITY_ORG_REGAIN × (1 − reliability)` at rest (−3% at 90%), `RELIABILITY_ORG_MOVING ×
//!   (1 − reliability)` while moving (−10% at 90%);
//! - `moving`: `HOURLY_ORG_MOVEMENT_IMPACT` (−20%) while moving. Despite the define's comment ("how much org is lost
//!   every hour while moving"), it lowers the regain: a division at full organisation that marched 32 hours stayed full;
//! - `low`: `FASTER_ORG_REGAIN_MULT` (+100%) below `FASTER_ORG_REGAIN_LEVEL` (25%) of full organisation;
//! - `high`: `SLOWER_ORG_REGAIN_MULT` (−50%) above `SLOWER_ORG_REGAIN_LEVEL` (80%).
//!
//! The level that decides `low` and `high` is the one at the start of the hour (O7: 14.63 + 0.636 → 15.26, then
//! 0.336 an hour). **Guesses** (`docs/CANON.md`): the exact edges (strictly below 25%, strictly above 80%); the term
//! is not clamped, so a negative sum (only below infrastructure 1 at high organisation while moving) loses
//! organisation; a division in a battle gains nothing (the stat's own description: regained "when not in combat"),
//! counting every attacker and defender of a battle, also those not fighting yet; reliability above 100% (designs)
//! gives a bonus, as the formula does without a cap. Not modelled: supply (`OUT_OF_SUPPLY_MORALE`), modifiers
//! (`army_org_regain`, `local_org_regain`, `army_morale_factor`), recent paradrops.

use std::collections::BTreeSet;

use common::Fixed;
use data::defines::Defines;

use crate::army::DivisionId;
use crate::movement::MissingDefine;
use crate::world::World;
use crate::{Pulse, Rules, System};

/// The regain constants from the defines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrgRules {
    /// `INFRA_ORG_IMPACT`.
    pub infrastructure_impact: Fixed,
    /// `RELIABILITY_ORG_REGAIN`.
    pub reliability_at_rest: Fixed,
    /// `RELIABILITY_ORG_MOVING`.
    pub reliability_moving: Fixed,
    /// `HOURLY_ORG_MOVEMENT_IMPACT`.
    pub moving: Fixed,
    /// `FASTER_ORG_REGAIN_LEVEL`.
    pub low_level: Fixed,
    /// `FASTER_ORG_REGAIN_MULT`.
    pub low_bonus: Fixed,
    /// `SLOWER_ORG_REGAIN_LEVEL`.
    pub high_level: Fixed,
    /// `SLOWER_ORG_REGAIN_MULT`.
    pub high_penalty: Fixed,
}

impl OrgRules {
    pub fn from_defines(defines: &Defines) -> Result<OrgRules, MissingDefine> {
        let number = |name: &str| {
            let path = format!("NDefines.NMilitary.{name}");
            defines.number(&path).ok_or(MissingDefine(path))
        };
        Ok(OrgRules {
            infrastructure_impact: number("INFRA_ORG_IMPACT")?,
            reliability_at_rest: number("RELIABILITY_ORG_REGAIN")?,
            reliability_moving: number("RELIABILITY_ORG_MOVING")?,
            moving: number("HOURLY_ORG_MOVEMENT_IMPACT")?,
            low_level: number("FASTER_ORG_REGAIN_LEVEL")?,
            low_bonus: number("FASTER_ORG_REGAIN_MULT")?,
            high_level: number("SLOWER_ORG_REGAIN_LEVEL")?,
            high_penalty: number("SLOWER_ORG_REGAIN_MULT")?,
        })
    }
}

/// What one division's regain depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Situation {
    pub organisation: Fixed,
    /// Full organisation.
    pub maximum: Fixed,
    /// Recovery rate.
    pub recovery: Fixed,
    /// Average reliability, 0..=1.
    pub reliability: Fixed,
    /// Infrastructure level and its maximum where the division stands; `None` where unknown (no term then).
    pub infrastructure: Option<(i64, i64)>,
    pub moving: bool,
}

/// The sum of the percentage terms, `1 + ...`.
pub fn factor(rules: &OrgRules, s: &Situation) -> Fixed {
    let mut factor = Fixed::ONE;
    if let Some((level, max)) = s.infrastructure
        && let Some(share) = Fixed::from_int(level).checked_div(Fixed::from_int(max))
        && let Some(half) = Fixed::ONE.checked_div(Fixed::from_int(2))
    {
        factor += rules.infrastructure_impact * (share - half);
    }
    let unreliability = Fixed::ONE - s.reliability;
    if s.moving {
        factor += rules.reliability_moving * unreliability + rules.moving;
    } else {
        factor += rules.reliability_at_rest * unreliability;
    }
    if let Some(level) = s.organisation.checked_div(s.maximum) {
        if level < rules.low_level {
            factor += rules.low_bonus;
        } else if level > rules.high_level {
            factor += rules.high_penalty;
        }
    }
    factor
}

/// Organisation gained in one hour (negative: lost).
pub fn hourly_regain(rules: &OrgRules, s: &Situation) -> Fixed {
    s.recovery * factor(rules, s)
}

/// Divisions taking part in a battle: every attacker and defender listed.
pub fn in_battle(world: &World) -> BTreeSet<DivisionId> {
    world.battles.values().flat_map(|b| b.attackers.iter().chain(&b.defenders)).copied().collect()
}

/// Regains organisation for every division not in a battle, in id order. Hourly; runs after movement and combat.
#[derive(Debug, Default)]
pub struct OrgRegain;

impl System for OrgRegain {
    fn name(&self) -> &str {
        "organisation regain"
    }

    fn pulse(&self) -> Pulse {
        Pulse::Hourly
    }

    fn run(&self, world: &mut World, rules: &Rules) {
        let Some(org) = rules.organisation.as_ref() else { return };
        let fighting = in_battle(world);
        let max_infra = rules.network.infrastructure_max;
        for (id, d) in world.divisions.iter_mut() {
            if fighting.contains(id) {
                continue;
            }
            let Some(stats) = world.templates.get(d.template.0 as usize).map(|t| &t.stats) else { continue };
            let infrastructure = rules
                .network
                .nodes
                .get(&d.location)
                .filter(|_| max_infra > 0)
                .map(|n| ((max_infra - n.infrastructure_gap).max(0), max_infra));
            let situation = Situation {
                organisation: d.organisation,
                maximum: stats.organisation,
                recovery: stats.recovery,
                reliability: stats.reliability,
                infrastructure,
                moving: d.movement.is_some(),
            };
            let gained = hourly_regain(org, &situation);
            d.organisation = (d.organisation + gained).clamp(Fixed::ZERO, stats.organisation.max(Fixed::ZERO));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(s: &str) -> Fixed {
        Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
    }

    /// The base game's defines (1.20.1, `0fd124c5`).
    fn rules() -> OrgRules {
        OrgRules {
            infrastructure_impact: f("0.5"),
            reliability_at_rest: f("-0.3"),
            reliability_moving: f("-1.0"),
            moving: f("-0.2"),
            low_level: f("0.25"),
            low_bonus: f("1.0"),
            high_level: f("0.80"),
            high_penalty: f("-0.5"),
        }
    }

    fn infantry(organisation: &str, infrastructure: i64, moving: bool) -> Situation {
        Situation {
            organisation: f(organisation),
            maximum: f("60"),
            recovery: f("0.3"),
            reliability: f("0.9"),
            infrastructure: Some((infrastructure, 5)),
            moving,
        }
    }

    /// The four tooltips of oracle O7 ("Hourly Recovery"), all for six-battalion infantry (recovery 0.30, 90%).
    #[test]
    fn oracle_o7_tooltips() {
        let r = rules();
        // A in Warsaw (infrastructure 4) at 45/60: +15% -3%.
        assert_eq!(hourly_regain(&r, &infantry("45", 4, false)), f("0.336"));
        // C in Kielce (3) at 9/60: +5% -3% +100%.
        assert_eq!(hourly_regain(&r, &infantry("9", 3, false)), f("0.606"));
        // B in Polesie (2) at 60/60: -5% -3% -50%.
        assert_eq!(hourly_regain(&r, &infantry("60", 2, false)), f("0.126"));
        // B marching out of Polesie at 60/60: -5% -10% -20% -50%.
        assert_eq!(hourly_regain(&r, &infantry("60", 2, true)), f("0.045"));
    }

    /// The hourly readings of O7, shown by the game cut to whole numbers: C zeroed in Warsaw on 4 January 9:00.
    #[test]
    fn oracle_o7_hourly_readings() {
        let r = rules();
        let mut s = infantry("0", 4, false);
        let mut shown = Vec::new();
        for _ in 0..27 {
            s.organisation += hourly_regain(&r, &s);
            shown.push(s.organisation.trunc());
        }
        let measured: [(usize, i64); 14] = [
            (1, 0),
            (2, 1),
            (3, 1),
            (4, 2),
            (5, 3),
            (6, 3),
            (7, 4),
            (13, 8),
            (19, 12),
            (20, 12),
            (21, 13),
            (22, 13),
            (23, 14),
            (24, 15),
        ];
        for (hour, value) in measured {
            assert_eq!(shown[hour - 1], value, "hour {hour}: {shown:?}");
        }
        // 26 hours: still 15; 27: 16 (0.336 an hour above 15).
        assert_eq!((shown[25], shown[26]), (15, 16), "{shown:?}");
    }

    /// A zeroed in Warsaw at 12:00 on 1 January, read until 6 January: every reading of O7.
    #[test]
    fn oracle_o7_long_run() {
        let r = rules();
        let mut s = infantry("0", 4, false);
        let mut shown = vec![0];
        for _ in 0..115 {
            s.organisation += hourly_regain(&r, &s);
            shown.push(s.organisation.trunc());
        }
        let measured: [(usize, i64); 26] = [
            (1, 0),
            (5, 3),
            (9, 5),
            (17, 10),
            (32, 17),
            (54, 25),
            (56, 26),
            (57, 26),
            (58, 26),
            (59, 27),
            (60, 27),
            (61, 27),
            (62, 28),
            (64, 28),
            (65, 29),
            (67, 29),
            (68, 30),
            (69, 30),
            (96, 39),
            (97, 39),
            (98, 40),
            (100, 40),
            (101, 41),
            (103, 41),
            (104, 42),
            (115, 45),
        ];
        for (hour, value) in measured {
            assert_eq!(shown[hour], value, "hour {hour}");
        }
    }

    /// C zeroed while marching through Kielce (infrastructure 3): 4 after 9 hours, 11 after 22.
    #[test]
    fn oracle_o7_marching() {
        let r = rules();
        let mut s = infantry("0", 3, true);
        assert_eq!(hourly_regain(&r, &s), f("0.525"));
        let mut shown = vec![0];
        for _ in 0..22 {
            s.organisation += hourly_regain(&r, &s);
            shown.push(s.organisation.trunc());
        }
        assert_eq!((shown[9], shown[22]), (4, 11));
    }

    #[test]
    fn no_infrastructure_term_where_unknown() {
        let r = rules();
        let s = Situation { infrastructure: None, ..infantry("30", 0, false) };
        assert_eq!(hourly_regain(&r, &s), f("0.291"));
    }
}
