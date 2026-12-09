//! Division statistics from a template, its sub-units and the equipment they use (milestone M4, step 2).
//!
//! Every rule here is **wiki-only** until oracle scenario O3 (`oracle/README.md`) confirms it; see `docs/CANON.md`,
//! "Division statistics". In short:
//!
//! - a battalion's combat values come from its equipment: for each needed equipment type, the stat of the chosen
//!   equipment (not multiplied by the amount needed), summed over the types, then multiplied by `1 + modifier` where
//!   the sub-unit writes the same key (`soft_attack = -0.5` means half). Sub-unit sizes (`max_strength`,
//!   `max_organisation`, `combat_width`, ...) are absolute values of the battalion;
//! - `battalion_mult = { category = X <stat> = N add = yes }` written on a sub-unit changes every battalion of the
//!   division whose categories include `X`: `add = yes` adds `N` (verified by O3, engineer entrenchment), otherwise
//!   the stat is multiplied by `1 + N` (guess);
//! - a division sums its battalions, except organisation (average over line battalions and support companies,
//!   verified by O3), armor and piercing (a weight of `NDefines.NMilitary.ARMOR_VS_AVERAGE` on the highest value,
//!   the rest on the average), hardness (average of the line battalions) and speed (the slowest battalion that
//!   affects speed).
//!
//! Recovery rate (average `default_morale`) and reliability (average over the battalions of each battalion's average
//! over its equipment types, O3/O3b) feed organisation regain ([`crate::organisation`], oracle O7).
//!
//! Not applied yet: technology, doctrine and country modifiers (they need the script layer, M5), terrain blocks,
//! reliability bonuses of support companies, experience. `battalion_mult` keys that are none of the stats here are
//! ignored.

use std::collections::BTreeMap;
use std::fmt;

use common::Fixed;
use data::defines::Defines;
use data::equipment::Equipment;
use data::oob::{DivisionTemplateDef, TemplateSlot};
use data::units::{SubUnitDef, Units};

/// Combat values a battalion takes from its equipment and that the sub-unit may modify by a factor.
/// Key names as written in `common/units/equipment/*.txt` and `common/units/*.txt`.
const EQUIPMENT_KEYS: [&str; 8] = [
    "soft_attack",
    "hard_attack",
    "air_attack",
    "defense",
    "breakthrough",
    "ap_attack",
    "armor_value",
    "maximum_speed",
];

/// The weight define for armor and piercing (`ARMOR_VS_AVERAGE = 0.4`, "how to weight in highest armor & pen vs the
/// division average").
const ARMOR_VS_AVERAGE: &str = "NDefines.NMilitary.ARMOR_VS_AVERAGE";

/// Statistics of one battalion or support company.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BattalionStats {
    pub sub_unit: String,
    pub soft_attack: Fixed,
    pub hard_attack: Fixed,
    pub air_attack: Fixed,
    pub defense: Fixed,
    pub breakthrough: Fixed,
    /// `ap_attack`.
    pub piercing: Fixed,
    /// `armor_value`.
    pub armor: Fixed,
    /// Highest hardness among the equipment (guess for battalions with several equipment types).
    pub hardness: Fixed,
    /// `maximum_speed` in km/h; `None` when no equipment gives a speed.
    pub speed: Option<Fixed>,
    /// `max_strength` (HP).
    pub hp: Fixed,
    pub organisation: Fixed,
    pub combat_width: Fixed,
    pub manpower: Fixed,
    pub suppression: Fixed,
    pub recon: Fixed,
    pub entrenchment: Fixed,
    pub initiative: Fixed,
    pub weight: Fixed,
    pub supply_consumption: Fixed,
    /// `default_morale`: organisation regained an hour, before the regain's modifiers ([`crate::organisation`]).
    pub recovery: Fixed,
    /// Average `reliability` of the needed equipment types, each type once whatever the amount (O3: an engineer
    /// company with rifles at 90% and support equipment at 80% counts 85%); 1 without equipment (guess).
    pub reliability: Fixed,
    /// `affects_speed = no` support companies do not slow the division.
    pub affects_speed: bool,
}

/// Statistics of a whole division.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DivisionStats {
    pub soft_attack: Fixed,
    pub hard_attack: Fixed,
    pub air_attack: Fixed,
    pub defense: Fixed,
    pub breakthrough: Fixed,
    pub piercing: Fixed,
    pub armor: Fixed,
    pub hardness: Fixed,
    pub speed: Option<Fixed>,
    pub hp: Fixed,
    pub organisation: Fixed,
    pub combat_width: Fixed,
    pub manpower: Fixed,
    pub suppression: Fixed,
    pub recon: Fixed,
    pub entrenchment: Fixed,
    pub initiative: Fixed,
    pub weight: Fixed,
    pub supply_consumption: Fixed,
    /// Recovery rate: the average `default_morale` of the battalions and companies (O7: the game's tooltip, "6 ×
    /// Infantry +0.30, average base value 0.30").
    pub recovery: Fixed,
    /// Average reliability: the mean of the battalions' and companies' [`BattalionStats::reliability`] (O3: 88.6%,
    /// O3b: 85.0%; an average weighted by the amounts would give 89.6% and 88.9%).
    pub reliability: Fixed,
    /// Line battalions (`regiments`) and support companies, in template order.
    pub battalions: Vec<BattalionStats>,
}

/// Why stats could not be computed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DivisionError {
    /// The template names a sub-unit that does not exist.
    UnknownSubUnit(String),
    /// A sub-unit needs an equipment type for which no equipment was chosen.
    NoEquipmentChosen { sub_unit: String, archetype: String },
    /// The chosen equipment does not exist or its inheritance cannot be resolved.
    UnknownEquipment(String),
    /// A define the rules need is missing from `common/defines`.
    MissingDefine(&'static str),
    /// The template has no battalions.
    Empty,
}

impl fmt::Display for DivisionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DivisionError::UnknownSubUnit(s) => write!(f, "unknown sub-unit `{s}`"),
            DivisionError::NoEquipmentChosen { sub_unit, archetype } => {
                write!(f, "sub-unit `{sub_unit}` needs `{archetype}`, but no equipment of that type was chosen")
            }
            DivisionError::UnknownEquipment(e) => write!(f, "unknown or unresolvable equipment `{e}`"),
            DivisionError::MissingDefine(d) => write!(f, "missing define `{d}`"),
            DivisionError::Empty => write!(f, "the template has no battalions"),
        }
    }
}

impl std::error::Error for DivisionError {}

/// Which equipment fills each needed equipment type (archetype name → equipment name), for example the newest
/// equipment a country has researched. Choosing it is the caller's job.
pub type EquipmentChoice = BTreeMap<String, String>;

/// Designs by the name an [`EquipmentChoice`] uses for them: the equipment definitions they amount to
/// ([`crate::design::design_stats`]). A chosen name found here is used instead of the equipment of that name.
pub type Designs = BTreeMap<String, data::equipment::EquipmentDef>;

/// Statistics of one battalion of `sub_unit` equipped according to `choice`.
pub fn battalion(
    units: &Units,
    equipment: &Equipment,
    sub_unit: &str,
    choice: &EquipmentChoice,
) -> Result<BattalionStats, DivisionError> {
    battalion_with(units, equipment, &Designs::new(), sub_unit, choice)
}

/// [`battalion`], with `designs` for chosen names that are designs.
pub fn battalion_with(
    units: &Units,
    equipment: &Equipment,
    designs: &Designs,
    sub_unit: &str,
    choice: &EquipmentChoice,
) -> Result<BattalionStats, DivisionError> {
    let def = units.sub_units.get(sub_unit).ok_or_else(|| DivisionError::UnknownSubUnit(sub_unit.to_string()))?;

    let mut from_equipment = [Fixed::ZERO; EQUIPMENT_KEYS.len()];
    let mut speed: Option<Fixed> = None;
    let mut hardness = Fixed::ZERO;
    let mut hp_from_equipment = Fixed::ZERO;
    let mut reliability_sum = Fixed::ZERO;
    let mut types = 0;
    for (archetype, _amount) in &def.need {
        let chosen = choice.get(archetype).ok_or_else(|| DivisionError::NoEquipmentChosen {
            sub_unit: sub_unit.to_string(),
            archetype: archetype.clone(),
        })?;
        let eq = match designs.get(chosen) {
            Some(design) => design.clone(),
            None => equipment.effective(chosen).ok_or_else(|| DivisionError::UnknownEquipment(chosen.clone()))?,
        };
        for (i, key) in EQUIPMENT_KEYS.iter().enumerate() {
            let Some(value) = eq.number(key) else { continue };
            if *key == "maximum_speed" {
                // `transport` is the "Equipment that sets the unit's speed": only it counts when written (O6: the
                // Panzer-Division's motorized battalions, `transport = motorized_equipment`, do not hold it to the
                // 4 km/h of their infantry equipment). Otherwise, a guess: the slowest equipment sets the speed.
                if def.transport.as_ref().is_some_and(|t| t != archetype) {
                    continue;
                }
                speed = Some(speed.map_or(value, |s| s.min(value)));
            } else {
                from_equipment[i] += value;
            }
        }
        if let Some(h) = eq.number("hardness") {
            hardness = hardness.max(h);
        }
        // `scaled_by_reliability` (the base game uses it only for `max_strength = 0.5` of tank chassis): the value
        // times the reliability, which counts up to 100% ("For 100%+ Reliability tanks it should increase the HP of
        // Light/Medium/Heavy/... Armor to 3.5 HP from 2 HP", 1.19 patch notes; the cap is read from that phrase).
        let own_reliability = eq.number("reliability").unwrap_or(Fixed::ONE);
        let reliability = own_reliability.min(Fixed::ONE);
        for (k, v) in &eq.scaled_by_reliability {
            if k == "max_strength" {
                hp_from_equipment += *v * reliability;
            }
        }
        reliability_sum += own_reliability;
        types += 1;
    }
    let reliability = reliability_sum.checked_div(Fixed::from_int(types)).unwrap_or(Fixed::ONE);

    let modified = |i: usize| from_equipment[i] * (Fixed::ONE + own(def, EQUIPMENT_KEYS[i]));
    let speed = speed.map(|s| s * (Fixed::ONE + own(def, "maximum_speed")));
    let affects_speed = !def.flags.iter().any(|(k, v)| k == "affects_speed" && !*v);

    Ok(BattalionStats {
        sub_unit: sub_unit.to_string(),
        soft_attack: modified(0),
        hard_attack: modified(1),
        air_attack: modified(2),
        defense: modified(3),
        breakthrough: modified(4),
        piercing: modified(5),
        armor: modified(6),
        hardness,
        speed,
        // The sub-unit's own `max_strength` plus the equipment's, which it multiplies like other stats: 2 + 0.5 × 3 =
        // 3.5, 0.5 + 0.5 × 1.5 = 1.25 and 0.1 + 0.5 × 1.1 = 0.65, the three values of the 1.19 patch notes; O6: 3.2
        // and 3.3 HP for light tank battalions of 86.45% and 91% reliability.
        hp: own(def, "max_strength") + hp_from_equipment * (Fixed::ONE + own(def, "max_strength")),
        organisation: own(def, "max_organisation"),
        combat_width: own(def, "combat_width"),
        manpower: own(def, "manpower"),
        suppression: own(def, "suppression"),
        recon: own(def, "recon"),
        entrenchment: own(def, "entrenchment"),
        initiative: own(def, "initiative"),
        weight: own(def, "weight"),
        supply_consumption: own(def, "supply_consumption"),
        recovery: own(def, "default_morale"),
        reliability,
        affects_speed,
    })
}

/// Statistics of a division built from `template`, every battalion equipped according to `choice`.
pub fn division(
    units: &Units,
    equipment: &Equipment,
    defines: &Defines,
    template: &DivisionTemplateDef,
    choice: &EquipmentChoice,
) -> Result<DivisionStats, DivisionError> {
    division_with(units, equipment, &Designs::new(), defines, template, choice)
}

/// [`division`], with `designs` for chosen names that are designs.
pub fn division_with(
    units: &Units,
    equipment: &Equipment,
    designs: &Designs,
    defines: &Defines,
    template: &DivisionTemplateDef,
    choice: &EquipmentChoice,
) -> Result<DivisionStats, DivisionError> {
    let weight = defines.number(ARMOR_VS_AVERAGE).ok_or(DivisionError::MissingDefine(ARMOR_VS_AVERAGE))?;
    let stats = |slots: &[TemplateSlot]| -> Result<Vec<BattalionStats>, DivisionError> {
        slots.iter().map(|s| battalion_with(units, equipment, designs, &s.sub_unit, choice)).collect()
    };
    let mut line = stats(&template.regiments)?;
    let mut support = stats(&template.support)?;
    if line.is_empty() && support.is_empty() {
        return Err(DivisionError::Empty);
    }

    // `battalion_mult` of every battalion, applied in template order (line battalions, then support companies).
    let sources: Vec<&str> = template.regiments.iter().chain(&template.support).map(|s| s.sub_unit.as_str()).collect();
    for source in sources {
        let Some(def) = units.sub_units.get(source) else { continue };
        for mult in &def.battalion_mult {
            for target in line.iter_mut().chain(support.iter_mut()) {
                let in_category =
                    units.sub_units.get(&target.sub_unit).is_some_and(|t| t.categories.contains(&mult.category));
                if !in_category {
                    continue;
                }
                for (key, value) in &mult.values {
                    if let Some(stat) = stat_mut(target, key) {
                        *stat = if mult.add { *stat + *value } else { *stat * (Fixed::ONE + *value) };
                    }
                }
            }
        }
    }
    let all: Vec<BattalionStats> = line.iter().chain(&support).cloned().collect();

    let sum = |f: fn(&BattalionStats) -> Fixed| all.iter().fold(Fixed::ZERO, |acc, b| acc + f(b));
    let max = |f: fn(&BattalionStats) -> Fixed| all.iter().map(f).max().unwrap_or(Fixed::ZERO);
    let count = Fixed::from_int(all.len() as i64);
    let average = |total: Fixed| total.checked_div(count).unwrap_or(Fixed::ZERO);
    let top_weighted = |f: fn(&BattalionStats) -> Fixed| weight * max(f) + (Fixed::ONE - weight) * average(sum(f));

    let hardness = if line.is_empty() {
        Fixed::ZERO
    } else {
        let total = line.iter().fold(Fixed::ZERO, |acc, b| acc + b.hardness);
        total.checked_div(Fixed::from_int(line.len() as i64)).unwrap_or(Fixed::ZERO)
    };
    let speed = all.iter().filter(|b| b.affects_speed).filter_map(|b| b.speed).min();

    Ok(DivisionStats {
        soft_attack: sum(|b| b.soft_attack),
        hard_attack: sum(|b| b.hard_attack),
        air_attack: sum(|b| b.air_attack),
        defense: sum(|b| b.defense),
        breakthrough: sum(|b| b.breakthrough),
        piercing: top_weighted(|b| b.piercing),
        armor: top_weighted(|b| b.armor),
        hardness,
        speed,
        hp: sum(|b| b.hp),
        organisation: average(sum(|b| b.organisation)),
        combat_width: sum(|b| b.combat_width),
        manpower: sum(|b| b.manpower),
        suppression: sum(|b| b.suppression),
        recon: sum(|b| b.recon),
        entrenchment: sum(|b| b.entrenchment),
        initiative: sum(|b| b.initiative),
        weight: sum(|b| b.weight),
        supply_consumption: sum(|b| b.supply_consumption),
        recovery: average(sum(|b| b.recovery)),
        reliability: average(sum(|b| b.reliability)),
        battalions: all,
    })
}

/// The battalion stat a `battalion_mult` key names (sub-unit and equipment key names), if we model it.
fn stat_mut<'a>(b: &'a mut BattalionStats, key: &str) -> Option<&'a mut Fixed> {
    Some(match key {
        "soft_attack" => &mut b.soft_attack,
        "hard_attack" => &mut b.hard_attack,
        "air_attack" => &mut b.air_attack,
        "defense" => &mut b.defense,
        "breakthrough" => &mut b.breakthrough,
        "ap_attack" => &mut b.piercing,
        "armor_value" => &mut b.armor,
        "hardness" => &mut b.hardness,
        "max_strength" => &mut b.hp,
        "max_organisation" => &mut b.organisation,
        "combat_width" => &mut b.combat_width,
        "manpower" => &mut b.manpower,
        "suppression" => &mut b.suppression,
        "recon" => &mut b.recon,
        "entrenchment" => &mut b.entrenchment,
        "initiative" => &mut b.initiative,
        "weight" => &mut b.weight,
        "supply_consumption" => &mut b.supply_consumption,
        "default_morale" => &mut b.recovery,
        "maximum_speed" => return b.speed.as_mut(),
        _ => return None,
    })
}

/// A number the sub-unit writes itself, zero when absent.
fn own(def: &SubUnitDef, key: &str) -> Fixed {
    def.number(key).unwrap_or(Fixed::ZERO)
}
