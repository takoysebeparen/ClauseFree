//! One division attacking one division in one province, resolved hour by hour (milestone M4, step 3).
//!
//! The rules are **wiki-only** (community wiki, "Land battle", read 2026-11-21 and 2026-11-22; see `docs/CANON.md`,
//! "Land combat resolution"); every number comes from `common/defines` (`NDefines.NMilitary`). Each hour, each side:
//!
//! - fires `random_round(attack / 10)` attacks, where attack = soft × (1 − target hardness) + hard × target hardness,
//!   scaled by its own strength in steps of 10% (90–99% strength fires 90%), and by the night penalty at night;
//!   experience and the combat tactics of both sides multiply the attack value (oracle O2g: the battle window shows
//!   "experience −25%" and "damage from the tactic +N%", the tactics' modifiers for one side added, the sum and the
//!   experience factor multiplied);
//! - the target has `random_round(value / 10)` defenses: defense for the defender, breakthrough for the attacker;
//! - each attack uses up one defense if any is left; it hits with chance `1 − BASE_CHANCE_TO_AVOID_HIT / 100` while
//!   the target had a defense left, `1 − CHANCE_TO_AVOID_HIT_AT_NO_DEF / 100` otherwise;
//! - a hit does `1dSTR_DICE × STR_DAMAGE_MODIFIER × EQUIPMENT_COMBAT_LOSS_FACTOR` strength (the last factor from
//!   oracle O2d) and `1dORG_DICE × ORG_DAMAGE_MODIFIER` organisation
//!   damage, times the piercing factor (`PIERCING_THRESHOLDS`, `PIERCING_THRESHOLD_DAMAGE_VALUES`).
//!
//! `random_round(x)` is `⌊x⌋ + 1` with probability `x − ⌊x⌋` (wiki). What the wiki does not give, and what this
//! module therefore takes as explicit [`Guesses`]: which hours are night, when a side stops fighting, and that both
//! sides fire at the same time (damage applied after both have fired).
//!
//! A division may start with part of its equipment ([`Setup`]); strength damage removes manpower, and equipment in
//! proportion to what the division still has (oracle O2f: equipment lost = manpower lost × 0.05 at half equipment).
//! Tactics are picked by weight every `TACTIC_SWAP_FREQUENCEY` hours from the lists in [`Setup`]; which tactics a
//! side may pick depends on triggers and doctrines (script layer, M5), so the caller gives the lists.
//!
//! Terrain and rivers ([`Setup::terrain`], [`Setup::river`]) multiply the attacker's attack and, by default, its
//! breakthrough (wiki, "Land battle"; a hypothesis until oracle O4).
//!
//! Not modelled yet: sub-unit terrain modifiers, forts, entrenchment, counter tactics and phases, several divisions,
//! width, reserves, leaders, planning, supply, air, combat width penalties.

use std::fmt;

use common::Fixed;
use data::defines::Defines;

use crate::division::DivisionStats;
use crate::rng::Rng;

const SECTION: &str = "NDefines.NMilitary";

/// Combat constants read from the defines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombatRules {
    pub str_dice: u32,
    pub org_dice: u32,
    /// Dice used when the shooter's armor is above the target's piercing (`LAND_COMBAT_*_ARMOR_ON_SOFT_DICE_SIZE`).
    pub str_armor_dice: u32,
    pub org_armor_dice: u32,
    pub str_damage: Fixed,
    pub org_damage: Fixed,
    /// Share of the strength damage a division actually loses (`EQUIPMENT_COMBAT_LOSS_FACTOR`). Oracle O2d: the
    /// original's losses are 0.70 of `1d2 × 0.06` per hit, and a one-battalion attacker reported 741 of its 1000
    /// manpower lost, more than 0.70 × 1000, so the factor is on the strength lost, not only on the report. That this
    /// define is the cause is a guess (its value and its comment fit).
    pub strength_loss: Fixed,
    /// Hit chance while the target has defenses left (`1 − BASE_CHANCE_TO_AVOID_HIT / 100`).
    pub hit_with_defense: Fixed,
    /// Hit chance once the target has none (`1 − CHANCE_TO_AVOID_HIT_AT_NO_DEF / 100`).
    pub hit_without_defense: Fixed,
    /// (`piercing / armor` at least, damage factor), in file order.
    pub piercing: Vec<(Fixed, Fixed)>,
    /// `BASE_NIGHT_ATTACK_PENALTY` (−0.5 means half the attacks at night).
    pub night_penalty: Fixed,
    /// `RIVER_CROSSING_PENALTY` and `RIVER_CROSSING_PENALTY_LARGE`: the attacker's modifier when it attacks across a
    /// small or a large river.
    pub river_small: Fixed,
    pub river_large: Fixed,
    /// `COMBAT_MINIMUM_TIME` in hours.
    pub minimum_hours: u32,
    /// `TACTIC_SWAP_FREQUENCEY`: hours between tactic picks.
    pub tactic_swap_hours: u32,
    /// `UNIT_EXPERIENCE_PER_COMBAT_HOUR`: experience (0..=1) a division gains per hour of battle.
    pub experience_per_hour: Fixed,
    /// `UNIT_EXP_LEVELS`: experience needed for each level above "green", in file order.
    pub experience_levels: Vec<Fixed>,
    /// `EXPERIENCE_COMBAT_FACTOR`: combat factor per level (wiki: green −25%, trained 0, regular +25%, ...).
    pub experience_step: Fixed,
}

/// How a value follows the division's state: its share of equipment `e` and of manpower `m` (both 0..=1; for a
/// division that started with all its equipment `e = m` = current strength / maximum strength).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scaling {
    /// Does not depend on strength.
    None,
    /// Times `e`.
    Linear,
    /// Times `e` rounded down to tenths (the wiki's rule for damage output).
    Steps,
    /// Times `m × e`.
    Product,
    /// Times the equipment share the division started the battle with, fixed for the whole battle (wiki, "Land
    /// battle": "damage done to a unit's HP does not change the other stats of the unit before the combat is
    /// finished").
    Initial,
    /// Times `m` (strength, not equipment) rounded down to tenths, 1 only at full strength (wiki, "Land battle": "for
    /// strength less than 100% but greater or equal to 90%, the damage output is scaled by 90%").
    StrengthSteps,
}

/// How the hourly numbers of attacks and defenses are made whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counting {
    /// [`random_round`] (the wiki's rule), then each attack rolls to hit and rolls its dice.
    RandomRound,
    /// No rounding and no dice: the expected damage of fractional attacks against fractional defenses.
    /// Deterministic; a variant for testing whether rounding is the cause of a difference.
    Expected,
}

/// What the rules need but no source gives yet. Each field is a guess recorded in `docs/CANON.md`. The defaults are
/// the wiki's rules plus the first guesses; the other values exist so that variants can be tested against the
/// oracle (`crates/sim/tests/land_combat_variants.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guesses {
    /// `night[h - 1]` tells whether hour `h` (1..=24, as the game shows it) is night.
    pub night: [bool; 24],
    /// The hour of the day of the battle's first hour (1..=24).
    pub first_hour: u32,
    /// A side stops fighting when its organisation is at or below this value (or its strength is zero).
    pub stop_at_org: Fixed,
    pub counting: Counting,
    /// How the attacker's number of attacks follows its strength.
    pub attacks_scale: Scaling,
    /// How the defender's number of attacks follows its strength.
    pub defender_attacks_scale: Scaling,
    /// How the attacker's breakthrough (its defenses against the defender's attacks) follows its strength.
    pub breakthrough_scale: Scaling,
    /// How the defender's defense follows its strength.
    pub defense_scale: Scaling,
    /// How the damage of one hit follows the shooter's strength.
    pub damage_scale: Scaling,
    /// Whether the damage of one hit is divided by the target's share of strength.
    pub damage_taken_inverse: bool,
    /// Factor on attacks and defenses of both sides (for example 0.75 for "green" divisions, wiki). Used only when
    /// `experience_gain` is off.
    pub experience: Fixed,
    /// Both divisions start with no experience ("green") and gain `experience_per_hour` each hour of battle; the
    /// factor on each side's attacks and defenses is then its level's: `1 + step × (levels reached − 1)` (wiki,
    /// "Experience": land units change by whole levels).
    pub experience_gain: bool,
    /// With `experience_gain`: strength lost also removes the same share of the division's experience
    /// (`EXPERIENCE_LOSS_FACTOR = 1`, "percentage of experienced soldiers who die when manpower is removed").
    pub experience_lost_with_strength: bool,
    /// With `experience_gain`: each side's gain per hour is multiplied by the enemy's strength over its own
    /// (hypothesis: fighting a stronger enemy teaches more).
    pub experience_by_enemy_strength: bool,
    /// With `experience_gain`: factor on `experience_per_hour` (oracle O2h: an INF2–INF2 battle lost the green
    /// penalty between 481 and 732 hours, faster than the define alone gives).
    pub experience_rate: Fixed,
    /// With `experience_gain`: which values experience gained in the battle changes, as (attacker's attacks,
    /// attacker's breakthrough, defender's attacks, defender's defense); a value left out follows only the experience
    /// the division started the battle with (`experience` if it started green). A variant for locating where
    /// experience acts.
    pub experience_applies: [bool; 4],
    /// Whether the terrain and river modifiers of [`Setup`] also change the attacker's breakthrough, not only its
    /// attack (wiki, "Land battle": "the attacker receives attack and breakthrough penalties in rough terrain").
    pub terrain_on_breakthrough: bool,
    /// Factor on the damage of the attacker's hits (for example the average of combat tactics).
    pub attacker_damage: Fixed,
    /// Factor on the damage of the defender's hits.
    pub defender_damage: Fixed,
}

impl Default for Guesses {
    /// Night from 19:00 to 6:00 (12 of 24 hours), the battle starting at 13:00, a side stopping at zero organisation;
    /// attacks scaled by strength in steps of 10%, nothing else scaled; no experience or tactics factors.
    fn default() -> Guesses {
        let mut night = [false; 24];
        for (i, n) in night.iter_mut().enumerate() {
            let hour = i + 1;
            *n = hour >= 19 || hour <= 6;
        }
        Guesses {
            night,
            first_hour: 13,
            stop_at_org: Fixed::ZERO,
            counting: Counting::RandomRound,
            attacks_scale: Scaling::Steps,
            defender_attacks_scale: Scaling::Steps,
            breakthrough_scale: Scaling::None,
            defense_scale: Scaling::None,
            damage_scale: Scaling::None,
            damage_taken_inverse: false,
            experience: Fixed::ONE,
            experience_gain: false,
            experience_lost_with_strength: false,
            experience_by_enemy_strength: false,
            experience_rate: Fixed::ONE,
            experience_applies: [true; 4],
            terrain_on_breakthrough: true,
            attacker_damage: Fixed::ONE,
            defender_damage: Fixed::ONE,
        }
    }
}

impl Guesses {
    /// The same guesses without night (for measuring how much night matters).
    pub fn without_night(mut self) -> Guesses {
        self.night = [false; 24];
        self
    }

    /// The variant that fits the measured battles best (`docs/CANON.md`, "Land combat resolution", oracles O2–O2j): no
    /// night, green −25%, the observed experience gain (1.528 × the define, trained at hour 655), gained experience not
    /// changing the attacker's attacks, the attacker's attacks following manpower × equipment share and the
    /// defender's attacks and the attacker's breakthrough the equipment share. Its remaining errors (experienced
    /// divisions, the capped 1-1) are documented there. Not the default, because it is fitted, not derived.
    pub fn best_fit() -> Guesses {
        let fixed =
            |raw: i64, scale: i64| Fixed::from_int(raw).checked_div(Fixed::from_int(scale)).unwrap_or(Fixed::ONE);
        Guesses {
            attacks_scale: Scaling::Product,
            defender_attacks_scale: Scaling::Linear,
            breakthrough_scale: Scaling::Linear,
            defense_scale: Scaling::None,
            experience: fixed(3, 4),
            experience_gain: true,
            experience_rate: fixed(1528, 1000),
            experience_applies: [false, true, true, true],
            ..Guesses::default().without_night()
        }
    }

    /// The same guesses with `hours` night hours a day starting at 19:00.
    pub fn with_night_hours(mut self, hours: u32) -> Guesses {
        self.night = [false; 24];
        for i in 0..hours.min(24) {
            let hour = (18 + i) % 24 + 1;
            if let Some(n) = self.night.get_mut(hour as usize - 1) {
                *n = true;
            }
        }
        self
    }
}

/// A combat tactic one side may pick: its weight and its modifiers of the attacker's and the defender's attack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TacticChoice {
    pub weight: Fixed,
    pub attacker: Fixed,
    pub defender: Fixed,
}

impl TacticChoice {
    /// From a tactic of `common/combat_tactics.txt`: `base = { factor }` (its conditional modifiers are not
    /// evaluated), `attacker`, `defender` (missing numbers are 0). `None` without a positive weight.
    pub fn from_tactic(tactic: &data::combat_tactics::CombatTactic) -> Option<TacticChoice> {
        let weight = tactic.base_factor.filter(|w| *w > Fixed::ZERO)?;
        Some(TacticChoice {
            weight,
            attacker: tactic.number("attacker").unwrap_or(Fixed::ZERO),
            defender: tactic.number("defender").unwrap_or(Fixed::ZERO),
        })
    }
}

/// What a battle starts from, beyond the two divisions' stats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    /// Share of its equipment each division starts with (`start_equipment_factor` of an order of battle).
    pub attacker_equipment: Fixed,
    pub defender_equipment: Fixed,
    /// Tactics each side may pick; an empty list means no tactic.
    pub attacker_tactics: Vec<TacticChoice>,
    pub defender_tactics: Vec<TacticChoice>,
    /// Experience each division starts with (0..=1, `start_experience_factor` of an order of battle). At 0 the
    /// factor is [`Guesses::experience`] until experience is gained.
    pub attacker_experience: Fixed,
    pub defender_experience: Fixed,
    /// The attacker's modifier from the terrain of the defender's province (its category's `units = { attack }` in
    /// `common/terrain`, for example −0.15 in forest; 0 on plains). See [`terrain_attack`].
    pub terrain: Fixed,
    /// The attacker's modifier for crossing a river ([`CombatRules::river_small`] or `river_large`; 0 without one).
    pub river: Fixed,
}

/// The attacker's modifier from a terrain category: its `units = { attack = ... }` (0 if it has none). Sub-unit
/// terrain modifiers (`common/units`) are not applied yet; the infantry of these scenarios has none.
pub fn terrain_attack(category: &data::terrain::TerrainCategory) -> Fixed {
    category.unit_modifiers.iter().find(|(key, _)| key == "attack").map_or(Fixed::ZERO, |(_, value)| *value)
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            attacker_equipment: Fixed::ONE,
            defender_equipment: Fixed::ONE,
            attacker_tactics: Vec::new(),
            defender_tactics: Vec::new(),
            attacker_experience: Fixed::ZERO,
            defender_experience: Fixed::ZERO,
            terrain: Fixed::ZERO,
            river: Fixed::ZERO,
        }
    }
}

/// Picks one of `choices` with probability proportional to its weight.
fn pick_tactic(choices: &[TacticChoice], rng: &mut Rng) -> Option<TacticChoice> {
    let mut left: Fixed = choices.iter().map(|c| c.weight).fold(Fixed::ZERO, |a, b| a + b);
    for choice in choices {
        if left <= Fixed::ZERO {
            break;
        }
        let p = choice.weight.checked_div(left).unwrap_or(Fixed::ONE);
        if rng.chance(p) {
            return Some(*choice);
        }
        left -= choice.weight;
    }
    choices.last().copied()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CombatError {
    /// A define the rules need is missing or has the wrong type.
    MissingDefine(String),
    /// `PIERCING_THRESHOLDS` and `PIERCING_THRESHOLD_DAMAGE_VALUES` differ in length or are empty.
    BadPiercingTable,
}

impl fmt::Display for CombatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CombatError::MissingDefine(d) => write!(f, "missing or malformed define `{d}`"),
            CombatError::BadPiercingTable => write!(f, "piercing thresholds and damage values do not match"),
        }
    }
}

impl std::error::Error for CombatError {}

impl CombatRules {
    pub fn from_defines(defines: &Defines) -> Result<CombatRules, CombatError> {
        let number = |key: &str| {
            let path = format!("{SECTION}.{key}");
            defines.number(&path).ok_or(CombatError::MissingDefine(path))
        };
        let dice = |key: &str| -> Result<u32, CombatError> {
            let value = number(key)?;
            u32::try_from(value.trunc())
                .ok()
                .filter(|d| *d > 0)
                .ok_or_else(|| CombatError::MissingDefine(format!("{SECTION}.{key}")))
        };
        let list = |key: &str| -> Result<Vec<Fixed>, CombatError> {
            let path = format!("{SECTION}.{key}");
            let table =
                defines.get(&path).and_then(|v| v.as_table()).ok_or(CombatError::MissingDefine(path.clone()))?;
            table.list.iter().map(|v| v.as_number().ok_or(CombatError::MissingDefine(path.clone()))).collect()
        };
        let hundred = Fixed::from_int(100);
        let chance = |key: &str| -> Result<Fixed, CombatError> {
            let avoid = number(key)?;
            Ok(Fixed::ONE - avoid.checked_div(hundred).unwrap_or(Fixed::ZERO))
        };
        let thresholds = list("PIERCING_THRESHOLDS")?;
        let values = list("PIERCING_THRESHOLD_DAMAGE_VALUES")?;
        if thresholds.is_empty() || thresholds.len() != values.len() {
            return Err(CombatError::BadPiercingTable);
        }
        let minimum = number("COMBAT_MINIMUM_TIME")?;
        let swap = number("TACTIC_SWAP_FREQUENCEY")?;
        let experience_levels = list("UNIT_EXP_LEVELS")?;
        Ok(CombatRules {
            str_dice: dice("LAND_COMBAT_STR_DICE_SIZE")?,
            org_dice: dice("LAND_COMBAT_ORG_DICE_SIZE")?,
            str_armor_dice: dice("LAND_COMBAT_STR_ARMOR_ON_SOFT_DICE_SIZE")?,
            org_armor_dice: dice("LAND_COMBAT_ORG_ARMOR_ON_SOFT_DICE_SIZE")?,
            str_damage: number("LAND_COMBAT_STR_DAMAGE_MODIFIER")?,
            org_damage: number("LAND_COMBAT_ORG_DAMAGE_MODIFIER")?,
            strength_loss: number("EQUIPMENT_COMBAT_LOSS_FACTOR")?,
            hit_with_defense: chance("BASE_CHANCE_TO_AVOID_HIT")?,
            hit_without_defense: chance("CHANCE_TO_AVOID_HIT_AT_NO_DEF")?,
            piercing: thresholds.into_iter().zip(values).collect(),
            night_penalty: number("BASE_NIGHT_ATTACK_PENALTY")?,
            river_small: number("RIVER_CROSSING_PENALTY")?,
            river_large: number("RIVER_CROSSING_PENALTY_LARGE")?,
            minimum_hours: u32::try_from(minimum.trunc().max(0))
                .map_err(|_| CombatError::MissingDefine(format!("{SECTION}.COMBAT_MINIMUM_TIME")))?,
            tactic_swap_hours: u32::try_from(swap.trunc())
                .ok()
                .filter(|h| *h > 0)
                .ok_or_else(|| CombatError::MissingDefine(format!("{SECTION}.TACTIC_SWAP_FREQUENCEY")))?,
            experience_per_hour: number("UNIT_EXPERIENCE_PER_COMBAT_HOUR")?,
            experience_levels,
            experience_step: number("EXPERIENCE_COMBAT_FACTOR")?,
        })
    }

    /// Damage factor of `piercing` against `armor`: full damage against no armor, else the value of the first
    /// threshold that `piercing / armor` reaches.
    pub fn piercing_factor(&self, piercing: Fixed, armor: Fixed) -> Fixed {
        if armor <= Fixed::ZERO {
            return Fixed::ONE;
        }
        let ratio = piercing.checked_div(armor).unwrap_or(Fixed::ZERO);
        self.piercing
            .iter()
            .find(|(threshold, _)| ratio >= *threshold)
            .or(self.piercing.last())
            .map_or(Fixed::ONE, |(_, value)| *value)
    }

    /// Combat factor of a division with `experience`: green (below the first level) `1 − step`, then `+ step` per
    /// level reached.
    pub fn experience_factor(&self, experience: Fixed) -> Fixed {
        let reached = self.experience_levels.iter().filter(|level| experience >= **level).count();
        let reached = i64::try_from(reached).unwrap_or(0);
        Fixed::ONE + self.experience_step * Fixed::from_int(reached - 1)
    }
}

/// What one side lost in a battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Losses {
    pub organisation: Fixed,
    /// Strength (HP) lost; manpower lost is proportional to it.
    pub strength: Fixed,
    /// Share of the full equipment lost (0..=1).
    pub equipment: Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Winner {
    Attacker,
    Defender,
    /// Neither side stopped within the hour limit.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BattleResult {
    pub hours: u32,
    pub winner: Winner,
    pub attacker: Losses,
    pub defender: Losses,
}

/// What changes about one division while it fights: everything a battle needs besides its [`DivisionStats`]. A
/// battle in the world keeps one per division engaged ([`crate::army`]); [`battle_with`] keeps two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fighter {
    /// Strength (HP) left.
    pub strength: Fixed,
    /// Share of the full equipment the division has (0..=1).
    pub equipment: Fixed,
    /// Share of the full equipment the division started the battle with.
    pub start_equipment: Fixed,
    pub organisation: Fixed,
    /// Hours of battle counted towards experience, when [`Guesses::experience_gain`] is on. Kept as hours, not as
    /// experience, because one hour's gain (`0.0001 × 1.528`) is finer than `Fixed` resolves.
    pub experience_hours: Fixed,
    /// Experience the division entered the battle with (0..=1, `start_experience_factor` of an order of battle).
    pub start_experience: Fixed,
}

impl Fighter {
    /// A division entering a battle with `strength`, `organisation`, a share `equipment` of its equipment and
    /// `experience` (0..=1).
    pub fn entering(strength: Fixed, organisation: Fixed, equipment: Fixed, experience: Fixed) -> Fighter {
        let equipment = equipment.clamp(Fixed::ZERO, Fixed::ONE);
        Fighter {
            strength,
            equipment,
            start_equipment: equipment,
            organisation,
            experience_hours: Fixed::ZERO,
            start_experience: experience.clamp(Fixed::ZERO, Fixed::ONE),
        }
    }

    /// Whether the division can no longer fight ([`Guesses::stop_at_org`], or no strength left).
    pub fn stopped(&self, guesses: &Guesses) -> bool {
        self.organisation <= guesses.stop_at_org || self.strength <= Fixed::ZERO
    }

    /// Experience (0..=1) the division has now: what it entered with plus what the hours fought gave, when
    /// [`Guesses::experience_gain`] is on.
    pub fn experience(&self, rules: &CombatRules, guesses: &Guesses) -> Fixed {
        if !guesses.experience_gain {
            return self.start_experience;
        }
        let gained = self.experience_hours * rules.experience_per_hour * guesses.experience_rate;
        (self.start_experience + gained).clamp(Fixed::ZERO, Fixed::ONE)
    }
}

/// What lasts between the hours of one engagement of two divisions: hours fought and the tactics in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Engagement {
    pub hours: u32,
    pub attacker_tactic: Option<TacticChoice>,
    pub defender_tactic: Option<TacticChoice>,
}

/// A division's state during the battle.
#[derive(Debug, Clone, Copy)]
struct Side<'a> {
    stats: &'a DivisionStats,
    strength: Fixed,
    /// Share of the full equipment the division has (0..=1).
    equipment: Fixed,
    /// Share of the full equipment the division started the battle with.
    start_equipment: Fixed,
    organisation: Fixed,
    /// See [`Fighter::experience_hours`].
    experience_hours: Fixed,
    /// Experience the division entered the battle with (0..=1, `start_experience_factor` of an order of battle).
    start_experience: Fixed,
}

impl<'a> Side<'a> {
    fn of(stats: &'a DivisionStats, f: &Fighter) -> Side<'a> {
        Side {
            stats,
            strength: f.strength,
            equipment: f.equipment,
            start_equipment: f.start_equipment,
            organisation: f.organisation,
            experience_hours: f.experience_hours,
            start_experience: f.start_experience,
        }
    }

    fn fighter(&self) -> Fighter {
        Fighter {
            strength: self.strength,
            equipment: self.equipment,
            start_equipment: self.start_equipment,
            organisation: self.organisation,
            experience_hours: self.experience_hours,
            start_experience: self.start_experience,
        }
    }
    /// The factor experience gives this division's attacks and defenses. `applies` tells whether experience gained in
    /// this battle counts for the value in question ([`Guesses::experience_applies`]); where it does not, the value
    /// follows the experience the division started with for the whole battle.
    fn experience_factor(&self, rules: &CombatRules, guesses: &Guesses, applies: bool) -> Fixed {
        if guesses.experience_gain && applies {
            let experience =
                self.start_experience + self.experience_hours * rules.experience_per_hour * guesses.experience_rate;
            rules.experience_factor(experience)
        } else if self.start_experience > Fixed::ZERO {
            rules.experience_factor(self.start_experience)
        } else {
            guesses.experience
        }
    }

    /// Own strength (manpower) as a share of the maximum (0..=1).
    fn share(&self) -> Fixed {
        self.strength.checked_div(self.stats.hp).unwrap_or(Fixed::ZERO).clamp(Fixed::ZERO, Fixed::ONE)
    }

    /// The factor `scaling` gives in the current state.
    fn factor(&self, scaling: Scaling) -> Fixed {
        let e = self.equipment.clamp(Fixed::ZERO, Fixed::ONE);
        match scaling {
            Scaling::None => Fixed::ONE,
            Scaling::Linear => e,
            Scaling::Steps => {
                let tenths = (e * Fixed::from_int(10)).trunc().clamp(0, 10);
                Fixed::from_int(tenths).checked_div(Fixed::from_int(10)).unwrap_or(Fixed::ZERO)
            }
            Scaling::Product => self.share() * e,
            Scaling::Initial => self.start_equipment,
            Scaling::StrengthSteps => {
                let tenths = (self.share() * Fixed::from_int(10)).trunc().clamp(0, 10);
                Fixed::from_int(tenths).checked_div(Fixed::from_int(10)).unwrap_or(Fixed::ZERO)
            }
        }
    }

    /// Takes `strength` damage: manpower falls by it, equipment by the same share of what is left.
    fn lose_strength(&mut self, strength: Fixed, guesses: &Guesses) {
        let before = self.strength;
        self.strength = (self.strength - strength).max(Fixed::ZERO);
        let kept = self.strength.checked_div(before).unwrap_or(Fixed::ZERO);
        self.equipment = (self.equipment * kept).max(Fixed::ZERO);
        if guesses.experience_lost_with_strength {
            self.experience_hours = (self.experience_hours * kept).max(Fixed::ZERO);
        }
    }
}

/// `⌊x⌋`, plus one with probability `x − ⌊x⌋`. Negative `x` gives 0.
pub fn random_round(x: Fixed, rng: &mut Rng) -> u32 {
    if x <= Fixed::ZERO {
        return 0;
    }
    let whole = x.trunc();
    let extra = u32::from(rng.chance(x - Fixed::from_int(whole)));
    u32::try_from(whole).unwrap_or(u32::MAX).saturating_add(extra)
}

/// Damage one side deals to the other in one hour: (organisation, strength).
#[allow(clippy::too_many_arguments)]
/// How one side fires in one hour: its attack scaling and tactic factor, the target's defense value and scaling.
struct Volley {
    attack_scale: Scaling,
    tactic: Fixed,
    /// Other factors on the shooter's attack (terrain and river for the attacker).
    shooter_factor: Fixed,
    /// Other factors on the target's defense or breakthrough.
    target_factor: Fixed,
    target_defense: Fixed,
    defense_scale: Scaling,
    damage: Fixed,
    night: bool,
    /// Whether gained experience changes the shooter's attacks and the target's defenses
    /// ([`Guesses::experience_applies`]).
    shooter_experience: bool,
    target_experience: bool,
}

fn fire(
    shooter: &Side,
    target: &Side,
    volley: &Volley,
    rules: &CombatRules,
    guesses: &Guesses,
    rng: &mut Rng,
) -> (Fixed, Fixed) {
    let s = shooter.stats;
    let t = target.stats;
    let ten = Fixed::from_int(10);
    let mut attack = s.soft_attack * (Fixed::ONE - t.hardness) + s.hard_attack * t.hardness;
    attack = attack
        * shooter.factor(volley.attack_scale)
        * shooter.experience_factor(rules, guesses, volley.shooter_experience)
        * volley.tactic.max(Fixed::ZERO)
        * volley.shooter_factor;
    if volley.night {
        attack = attack * (Fixed::ONE + rules.night_penalty);
    }
    let damage = volley.damage;
    let defense = volley.target_defense
        * volley.target_factor
        * target.factor(volley.defense_scale)
        * target.experience_factor(rules, guesses, volley.target_experience);
    let attack = attack.checked_div(ten).unwrap_or(Fixed::ZERO);
    let defense = defense.checked_div(ten).unwrap_or(Fixed::ZERO);

    // Guess: the shooter's armor above the target's piercing replaces the dice (the defines call them "extra").
    let armored = s.armor > t.piercing;
    let (str_dice, org_dice) =
        if armored { (rules.str_armor_dice, rules.org_armor_dice) } else { (rules.str_dice, rules.org_dice) };
    let mut factor = rules.piercing_factor(s.piercing, t.armor) * damage * shooter.factor(guesses.damage_scale);
    if guesses.damage_taken_inverse {
        // At least 1% strength, so that the factor stays bounded.
        let share = target.share().max(Fixed::ONE.checked_div(Fixed::from_int(100)).unwrap_or(Fixed::ONE));
        factor = factor.checked_div(share).unwrap_or(factor);
    }

    if guesses.counting == Counting::Expected {
        let covered = attack.min(defense).max(Fixed::ZERO);
        let open = (attack - covered).max(Fixed::ZERO);
        let hits = covered * rules.hit_with_defense + open * rules.hit_without_defense;
        let mean =
            |dice: u32| Fixed::from_int(i64::from(dice) + 1).checked_div(Fixed::from_int(2)).unwrap_or(Fixed::ONE);
        let strength = hits * mean(str_dice) * rules.str_damage * rules.strength_loss * factor;
        let org = hits * mean(org_dice) * rules.org_damage * factor;
        return (org, strength);
    }

    let attacks = random_round(attack, rng);
    let mut defenses = random_round(defense, rng);
    let mut org = Fixed::ZERO;
    let mut strength = Fixed::ZERO;
    for _ in 0..attacks {
        let chance = if defenses > 0 {
            defenses -= 1;
            rules.hit_with_defense
        } else {
            rules.hit_without_defense
        };
        if rng.chance(chance) {
            let str_roll = Fixed::from_int(i64::from(rng.below(str_dice)) + 1);
            let org_roll = Fixed::from_int(i64::from(rng.below(org_dice)) + 1);
            strength += str_roll * rules.str_damage * rules.strength_loss * factor;
            org += org_roll * rules.org_damage * factor;
        }
    }
    (org, strength)
}

/// Fights `attacker` against `defender`, both starting at full strength, equipment and organisation, without
/// tactics, for at most `max_hours`.
pub fn battle(
    attacker: &DivisionStats,
    defender: &DivisionStats,
    rules: &CombatRules,
    guesses: &Guesses,
    max_hours: u32,
    rng: &mut Rng,
) -> BattleResult {
    battle_with(attacker, defender, &Setup::default(), rules, guesses, max_hours, rng)
}

/// Fights `attacker` against `defender` from `setup` (starting equipment, tactics), for at most `max_hours`.
pub fn battle_with(
    attacker: &DivisionStats,
    defender: &DivisionStats,
    setup: &Setup,
    rules: &CombatRules,
    guesses: &Guesses,
    max_hours: u32,
    rng: &mut Rng,
) -> BattleResult {
    let mut a =
        Fighter::entering(attacker.hp, attacker.organisation, setup.attacker_equipment, setup.attacker_experience);
    let mut d =
        Fighter::entering(defender.hp, defender.organisation, setup.defender_equipment, setup.defender_experience);
    let mut engagement = Engagement::default();
    let mut winner = Winner::None;
    while engagement.hours < max_hours {
        let hour_of_day = (guesses.first_hour.saturating_sub(1) + engagement.hours) % 24;
        let night = guesses.night.get(hour_of_day as usize).copied().unwrap_or(false);
        let fighting = Fighting { setup, night, rules, guesses };
        if let Some(w) = fighting.hour((attacker, &mut a), (defender, &mut d), &mut engagement, rng) {
            winner = w;
            break;
        }
    }
    let lost = |stats: &DivisionStats, f: &Fighter| Losses {
        organisation: stats.organisation - f.organisation,
        strength: stats.hp - f.strength,
        equipment: (f.start_equipment - f.equipment).max(Fixed::ZERO),
    };
    BattleResult { hours: engagement.hours, winner, attacker: lost(attacker, &a), defender: lost(defender, &d) }
}

/// The circumstances of one hour of an engagement.
#[derive(Debug, Clone, Copy)]
pub struct Fighting<'a> {
    /// Tactics each side may pick, terrain and river. Its starting equipment and experience are not used here: they
    /// are in the [`Fighter`]s.
    pub setup: &'a Setup,
    /// Whether the hour is night ([`Guesses::night`]).
    pub night: bool,
    pub rules: &'a CombatRules,
    pub guesses: &'a Guesses,
}

impl Fighting<'_> {
    /// One hour of `attacker` fighting `defender`: tactics are picked when due, both fire, damage lands, experience
    /// grows. Returns the winner once one side stops, but never before `COMBAT_MINIMUM_TIME` hours.
    pub fn hour(
        &self,
        attacker: (&DivisionStats, &mut Fighter),
        defender: (&DivisionStats, &mut Fighter),
        engagement: &mut Engagement,
        rng: &mut Rng,
    ) -> Option<Winner> {
        let (setup, rules, guesses, night) = (self.setup, self.rules, self.guesses, self.night);
        let (attacker, fa) = attacker;
        let (defender, fd) = defender;
        let mut a = Side::of(attacker, fa);
        let mut d = Side::of(defender, fd);
        // Wiki: the factors multiply, and the result is at least 1%.
        let one_percent = Fixed::ONE.checked_div(Fixed::from_int(100)).unwrap_or(Fixed::ZERO);
        let situation = ((Fixed::ONE + setup.terrain) * (Fixed::ONE + setup.river)).max(one_percent);
        let breakthrough_situation = if guesses.terrain_on_breakthrough { situation } else { Fixed::ONE };
        // Guess: the first pick at the first hour, then every `tactic_swap_hours` (O2g: unchanged 2 h after the
        // start, changed 14 h after).
        if engagement.hours.is_multiple_of(rules.tactic_swap_hours.max(1)) {
            engagement.attacker_tactic = pick_tactic(&setup.attacker_tactics, rng);
            engagement.defender_tactic = pick_tactic(&setup.defender_tactics, rng);
        }
        let (tactic_a, tactic_d) = (engagement.attacker_tactic, engagement.defender_tactic);
        let sum = |f: fn(&TacticChoice) -> Fixed| {
            Fixed::ONE + tactic_a.as_ref().map_or(Fixed::ZERO, f) + tactic_d.as_ref().map_or(Fixed::ZERO, f)
        };
        engagement.hours += 1;

        // Both sides fire on the state at the start of the hour; damage lands afterwards.
        let attack = Volley {
            attack_scale: guesses.attacks_scale,
            tactic: sum(|t| t.attacker),
            shooter_factor: situation,
            target_factor: Fixed::ONE,
            target_defense: defender.defense,
            defense_scale: guesses.defense_scale,
            damage: guesses.attacker_damage,
            night,
            shooter_experience: guesses.experience_applies[0],
            target_experience: guesses.experience_applies[3],
        };
        let answer = Volley {
            attack_scale: guesses.defender_attacks_scale,
            tactic: sum(|t| t.defender),
            shooter_factor: Fixed::ONE,
            target_factor: breakthrough_situation,
            target_defense: attacker.breakthrough,
            defense_scale: guesses.breakthrough_scale,
            damage: guesses.defender_damage,
            night,
            shooter_experience: guesses.experience_applies[2],
            target_experience: guesses.experience_applies[1],
        };
        let (org_to_d, str_to_d) = fire(&a, &d, &attack, rules, guesses, rng);
        let (org_to_a, str_to_a) = fire(&d, &a, &answer, rules, guesses, rng);
        a.organisation = (a.organisation - org_to_a).max(Fixed::ZERO);
        a.lose_strength(str_to_a, guesses);
        d.organisation = (d.organisation - org_to_d).max(Fixed::ZERO);
        d.lose_strength(str_to_d, guesses);
        if guesses.experience_gain {
            // Guess: experience is gained at the end of each hour of battle, by both sides alike.
            let (mut gain_a, mut gain_d) = (Fixed::ONE, Fixed::ONE);
            if guesses.experience_by_enemy_strength {
                gain_a = d.strength.checked_div(a.strength).unwrap_or(Fixed::ZERO);
                gain_d = a.strength.checked_div(d.strength).unwrap_or(Fixed::ZERO);
            }
            a.experience_hours += gain_a;
            d.experience_hours += gain_d;
        }
        *fa = a.fighter();
        *fd = d.fighter();

        if engagement.hours < rules.minimum_hours {
            return None;
        }
        // Guess: if both stop in the same hour, the attack fails.
        if fa.stopped(guesses) {
            return Some(Winner::Defender);
        }
        if fd.stopped(guesses) {
            return Some(Winner::Attacker);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> CombatRules {
        let f = |s: &str| Fixed::parse(s).unwrap_or(Fixed::ZERO);
        CombatRules {
            str_dice: 2,
            org_dice: 4,
            str_armor_dice: 2,
            org_armor_dice: 6,
            str_damage: f("0.06"),
            org_damage: f("0.053"),
            strength_loss: f("0.7"),
            hit_with_defense: f("0.1"),
            hit_without_defense: f("0.4"),
            piercing: vec![(f("1"), f("1")), (f("0.75"), f("0.8")), (f("0.5"), f("0.65")), (f("0"), f("0.5"))],
            night_penalty: f("-0.5"),
            river_small: f("-0.3"),
            river_large: f("-0.6"),
            minimum_hours: 4,
            tactic_swap_hours: 12,
            experience_per_hour: f("0.0001"),
            experience_levels: vec![f("0.1"), f("0.3"), f("0.75"), f("0.9")],
            experience_step: f("0.25"),
        }
    }

    #[test]
    fn random_round_keeps_the_mean() {
        let mut rng = Rng::new(1, 1);
        assert_eq!(random_round(Fixed::from_int(3), &mut rng), 3);
        assert_eq!(random_round(-Fixed::ONE, &mut rng), 0);
        let x = Fixed::parse("2.25").unwrap_or(Fixed::ZERO);
        let total: u32 = (0..10_000).map(|_| random_round(x, &mut rng)).sum();
        assert!((22_000..23_000).contains(&total), "{total}");
    }

    #[test]
    fn tactics_are_picked_by_weight() {
        let f = |s: &str| Fixed::parse(s).unwrap_or(Fixed::ZERO);
        let choices = [
            TacticChoice { weight: f("1"), attacker: f("0.1"), defender: Fixed::ZERO },
            TacticChoice { weight: f("3"), attacker: f("0.2"), defender: Fixed::ZERO },
        ];
        let mut rng = Rng::new(7, 7);
        let second = (0..10_000).filter(|_| pick_tactic(&choices, &mut rng).map(|c| c.weight) == Some(f("3"))).count();
        assert!((7_300..7_700).contains(&second), "{second}");
        assert_eq!(pick_tactic(&[], &mut rng), None);
    }

    #[test]
    fn equipment_falls_with_manpower() {
        let stats = DivisionStats { hp: Fixed::from_int(10), ..Default::default() };
        let f = |s: &str| Fixed::parse(s).unwrap_or(Fixed::ZERO);
        let mut side = Side {
            stats: &stats,
            strength: stats.hp,
            equipment: f("0.5"),
            start_equipment: f("0.5"),
            organisation: Fixed::ZERO,
            experience_hours: Fixed::ZERO,
            start_experience: Fixed::ZERO,
        };
        assert_eq!(side.factor(Scaling::StrengthSteps), Fixed::ONE);
        side.lose_strength(Fixed::from_int(2), &Guesses::default());
        assert_eq!(side.share(), f("0.8"));
        assert_eq!(side.equipment, f("0.4"));
        assert_eq!(side.factor(Scaling::Product), f("0.32"));
        // Fixed at the start of the battle, and strength (not equipment) in tenths.
        assert_eq!(side.factor(Scaling::Initial), f("0.5"));
        assert_eq!(side.factor(Scaling::StrengthSteps), f("0.8"));
        assert_eq!(side.factor(Scaling::Steps), f("0.4"));
        side.lose_strength(f("0.1"), &Guesses::default());
        assert_eq!(side.factor(Scaling::StrengthSteps), f("0.7"));
    }

    #[test]
    fn piercing_against_armor() {
        let r = rules();
        let f = |s: &str| Fixed::parse(s).unwrap_or(Fixed::ZERO);
        assert_eq!(r.piercing_factor(f("4"), Fixed::ZERO), Fixed::ONE);
        assert_eq!(r.piercing_factor(f("10"), f("10")), Fixed::ONE);
        assert_eq!(r.piercing_factor(f("8"), f("10")), f("0.8"));
        assert_eq!(r.piercing_factor(f("6"), f("10")), f("0.65"));
        assert_eq!(r.piercing_factor(f("1"), f("10")), f("0.5"));
    }

    #[test]
    fn experience_levels() {
        let r = rules();
        let f = |s: &str| Fixed::parse(s).unwrap_or(Fixed::ZERO);
        assert_eq!(r.experience_factor(Fixed::ZERO), f("0.75"));
        assert_eq!(r.experience_factor(f("0.0999")), f("0.75"));
        assert_eq!(r.experience_factor(f("0.1")), Fixed::ONE);
        assert_eq!(r.experience_factor(f("0.3")), f("1.25"));
        assert_eq!(r.experience_factor(Fixed::ONE), f("1.75"));
        // 1000 hours of battle make a green division trained.
        let mut xp = Fixed::ZERO;
        for _ in 0..1000 {
            xp += r.experience_per_hour;
        }
        assert_eq!(r.experience_factor(xp), Fixed::ONE, "{xp}");
    }

    #[test]
    fn starting_experience_and_where_it_applies() {
        let r = rules();
        let f = |s: &str| Fixed::parse(s).unwrap_or(Fixed::ZERO);
        let stats = DivisionStats { hp: Fixed::from_int(10), ..Default::default() };
        let side = Side {
            stats: &stats,
            strength: stats.hp,
            equipment: Fixed::ONE,
            start_equipment: Fixed::ONE,
            organisation: Fixed::ZERO,
            experience_hours: Fixed::ZERO,
            start_experience: f("0.2"),
        };
        let green = Guesses { experience: f("0.75"), ..Guesses::default() };
        // Without gain the starting experience decides; with gain a value it does not apply to keeps the starting
        // experience, whatever is gained in the battle.
        assert_eq!(side.experience_factor(&r, &green, true), Fixed::ONE);
        let gain = Guesses { experience_gain: true, ..green.clone() };
        let after_battle = Side { experience_hours: Fixed::from_int(1000), ..side };
        assert_eq!(after_battle.experience_factor(&r, &gain, true), f("1.25"));
        assert_eq!(after_battle.experience_factor(&r, &gain, false), Fixed::ONE);
        let green_side = Side { start_experience: Fixed::ZERO, ..after_battle };
        assert_eq!(green_side.experience_factor(&r, &gain, false), f("0.75"));
    }

    #[test]
    fn rough_terrain_and_rivers_weaken_the_attacker() {
        let r = rules();
        let f = |s: &str| Fixed::parse(s).unwrap_or(Fixed::ZERO);
        let stats = DivisionStats {
            soft_attack: f("36"),
            defense: f("132"),
            breakthrough: f("18"),
            hp: f("150"),
            organisation: f("60"),
            ..Default::default()
        };
        let g = Guesses::best_fit();
        let lost = |setup: &Setup| -> f64 {
            (0..200u64)
                .map(|i| {
                    let res = battle_with(&stats, &stats, setup, &r, &g, 24 * 365, &mut Rng::new(3, i));
                    res.defender.organisation.raw() as f64
                })
                .sum()
        };
        let plains = lost(&Setup::default());
        let forest = lost(&Setup { terrain: f("-0.15"), ..Setup::default() });
        let forest_river = lost(&Setup { terrain: f("-0.15"), river: r.river_small, ..Setup::default() });
        assert!(forest < plains, "{forest} {plains}");
        assert!(forest_river < forest, "{forest_river} {forest}");
    }

    /// A hash of many battles' results, pinned so that restructuring the loop cannot change a single random draw or
    /// rounding (the oracle comparisons in `tests/land_combat*.rs` rely on these exact results).
    #[test]
    fn battle_results_are_pinned() {
        let r = rules();
        let f = |s: &str| Fixed::parse(s).unwrap_or(Fixed::ZERO);
        let inf = DivisionStats {
            soft_attack: f("36"),
            hard_attack: f("6"),
            defense: f("132"),
            breakthrough: f("18"),
            piercing: f("4"),
            hp: f("150"),
            organisation: f("60"),
            ..Default::default()
        };
        let small = DivisionStats { soft_attack: f("12"), defense: f("44"), hp: f("50"), ..inf.clone() };
        let tactics = vec![
            TacticChoice { weight: f("4"), attacker: f("0.1"), defender: Fixed::ZERO },
            TacticChoice { weight: f("1"), attacker: Fixed::ZERO, defender: f("0.2") },
        ];
        let setups = [
            Setup::default(),
            Setup {
                attacker_equipment: f("0.5"),
                attacker_tactics: tactics.clone(),
                defender_tactics: tactics,
                defender_experience: f("0.2"),
                terrain: f("-0.15"),
                river: r.river_small,
                ..Setup::default()
            },
        ];
        let guesses =
            [Guesses::default(), Guesses::best_fit(), Guesses { counting: Counting::Expected, ..Guesses::default() }];
        let mut h = crate::hash::StateHasher::default();
        for (gi, g) in guesses.iter().enumerate() {
            for (si, setup) in setups.iter().enumerate() {
                for (pi, (a, d)) in [(&inf, &inf), (&inf, &small), (&small, &inf)].into_iter().enumerate() {
                    for seed in 0..4u64 {
                        let stream = (gi * 100 + si * 10 + pi) as u64;
                        let res = battle_with(a, d, setup, &r, g, 24 * 60, &mut Rng::new(seed, stream));
                        h.write_u32(res.hours);
                        h.write_u8(res.winner as u8);
                        for l in [res.attacker, res.defender] {
                            h.write_i64(l.organisation.raw());
                            h.write_i64(l.strength.raw());
                            h.write_i64(l.equipment.raw());
                        }
                    }
                }
            }
        }
        assert_eq!(h.finish(), 0x3644_fe3d_5212_3faa, "{:016x}", h.finish());
    }

    #[test]
    fn measured_experience_rate_makes_trained_at_hour_655() {
        // Oracles O2h, O2h2: the green penalty disappeared at 19:00 on 28 January, the 655th hour of a battle started
        // at 12:00 on 1 January, for both sides of INF2–INF2 and INF6–INF2.
        let r = rules();
        let rate = Fixed::parse("1.528").unwrap_or(Fixed::ZERO);
        // As the battle computes it: hours × per hour × rate.
        let after = |hours: i64| Fixed::from_int(hours) * r.experience_per_hour * rate;
        assert_eq!(r.experience_factor(after(654)), Fixed::parse("0.75").unwrap_or(Fixed::ZERO));
        assert_eq!(r.experience_factor(after(655)), Fixed::ONE);
    }
}
