//! Equipment designs (`create_equipment_variant`): an equipment type with modules in its slots and levels of its
//! upgrades, whose stats are the type's stats changed by both.
//!
//! **Sources and guesses** (`docs/CANON.md`, "Equipment designs"). The effects documentation
//! (`create_equipment_variant`) says that modules and upgrade levels not written are inherited from the parent
//! version ("Default 0. If not found the default variant will be used"), that `empty` clears a slot, and that without
//! `allow_without_tech` a design is only created once its type is researched. The default variant has the type's
//! `default_modules` and no upgrades. The stat arithmetic is **not documented**; until an oracle measures it, this
//! module computes, for every stat:
//!
//! `type value × (1 + Σ module multiply_stats + Σ level × upgrade share) + Σ module add_stats × (1 +
//! module_add_stats_multiplier of the type) + Σ level × upgrade add_stats`
//!
//! The order (shares on the type's own value only, additions after) is what the wiki's chassis table implies: it
//! shows 5.1, 6.3 and 7.4 km/h for chassis of 4, 5 and 6 km/h with the default gasoline engine (`+0.5`, `+15%`);
//! `(4 + 0.5) × 1.15` would show 5.2. That `module_add_stats_multiplier` scales module additions follows its name and
//! the 1.19 patch notes ("increase ... the stats added by modules"); that it leaves upgrades alone is a guess. Version
//! numbers of a country's designs of one type count from 1 in creation order (guess; version 0 is the default
//! variant). Modules with `add_average_stats` are not supported yet: a design using one is an error.

use std::collections::BTreeMap;
use std::fmt;

use common::Fixed;
use data::country_history::VariantDef;
use data::equipment::{Equipment, EquipmentDef};
use data::modules::Modules;
use data::upgrades::Upgrades;

/// Why a design's stats could not be computed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesignError {
    UnknownEquipment(String),
    UnknownModule(String),
    UnknownUpgrade(String),
    /// A module adds average stats, which are not modelled yet.
    AverageStats(String),
}

impl fmt::Display for DesignError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DesignError::UnknownEquipment(e) => write!(f, "unknown or unresolvable equipment type `{e}`"),
            DesignError::UnknownModule(m) => write!(f, "unknown module `{m}`"),
            DesignError::UnknownUpgrade(u) => write!(f, "unknown upgrade `{u}`"),
            DesignError::AverageStats(m) => write!(f, "module `{m}` adds average stats (not modelled yet)"),
        }
    }
}

impl std::error::Error for DesignError {}

/// A design with everything inherited resolved: the modules in each slot and the level of each upgrade.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Design {
    pub equipment: String,
    pub name: Option<String>,
    /// Slot → module, without empty slots, in slot order of the definition.
    pub modules: Vec<(String, String)>,
    pub upgrades: BTreeMap<String, i64>,
}

/// The default variant of `equipment`: its `default_modules` (empty ones dropped), no upgrades.
pub fn default_design(equipment: &Equipment, name: &str) -> Result<Design, DesignError> {
    let def = equipment.effective(name).ok_or_else(|| DesignError::UnknownEquipment(name.to_string()))?;
    let modules = def.default_modules.iter().filter(|(_, m)| m != "empty").cloned().collect();
    Ok(Design { equipment: name.to_string(), name: None, modules, upgrades: BTreeMap::new() })
}

/// Resolves `variant` on top of `parent` (the default variant when it has no parent version).
pub fn resolve(parent: &Design, variant: &VariantDef) -> Design {
    let mut d = Design {
        equipment: variant.equipment.clone(),
        name: variant.name.clone(),
        modules: parent.modules.clone(),
        upgrades: parent.upgrades.clone(),
    };
    for (slot, module) in &variant.modules {
        d.modules.retain(|(s, _)| s != slot);
        if module != "empty" {
            d.modules.push((slot.clone(), module.clone()));
        }
    }
    for (upgrade, level) in &variant.upgrades {
        d.upgrades.insert(upgrade.clone(), *level);
    }
    d
}

/// The equipment definition a design amounts to: the type's effective definition with its numbers replaced by the
/// design's stats (see the module documentation for the arithmetic).
pub fn design_stats(
    equipment: &Equipment,
    modules: &Modules,
    upgrades: &Upgrades,
    design: &Design,
) -> Result<EquipmentDef, DesignError> {
    let mut def = equipment
        .effective(&design.equipment)
        .ok_or_else(|| DesignError::UnknownEquipment(design.equipment.clone()))?;
    let mut multiply: BTreeMap<String, Fixed> = BTreeMap::new();
    let mut add: BTreeMap<String, Fixed> = BTreeMap::new();
    let add_factor = |key: &str| {
        Fixed::ONE
            + def
                .module_add_stats_multiplier
                .iter()
                .filter(|(k, _)| k == key)
                .map(|(_, v)| *v)
                .fold(Fixed::ZERO, |a, b| a + b)
    };
    for (_, name) in &design.modules {
        let m = modules.get(name).ok_or_else(|| DesignError::UnknownModule(name.clone()))?;
        if !m.stats.average.is_empty() {
            return Err(DesignError::AverageStats(name.clone()));
        }
        for (k, v) in &m.stats.add {
            *add.entry(k.clone()).or_insert(Fixed::ZERO) += *v * add_factor(k);
        }
        for (k, v) in &m.stats.multiply {
            *multiply.entry(k.clone()).or_insert(Fixed::ZERO) += *v;
        }
    }
    for (name, level) in &design.upgrades {
        let u = upgrades.get(name).ok_or_else(|| DesignError::UnknownUpgrade(name.clone()))?;
        let level = Fixed::from_int(*level);
        for (k, v) in &u.add {
            *add.entry(k.clone()).or_insert(Fixed::ZERO) += *v * level;
        }
        for (k, v) in &u.multiply {
            *multiply.entry(k.clone()).or_insert(Fixed::ZERO) += *v * level;
        }
    }
    let mut keys: Vec<String> = def.numbers.iter().map(|(k, _)| k.clone()).collect();
    keys.extend(add.keys().cloned());
    keys.extend(multiply.keys().cloned());
    keys.sort();
    keys.dedup();
    let mut numbers = Vec::with_capacity(keys.len());
    for key in keys {
        let base = def.number(&key).unwrap_or(Fixed::ZERO);
        let share = multiply.get(&key).copied().unwrap_or(Fixed::ZERO);
        let plus = add.get(&key).copied().unwrap_or(Fixed::ZERO);
        numbers.push((key, base * (Fixed::ONE + share) + plus));
    }
    def.numbers = numbers;
    Ok(def)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_inherits_and_overrides() {
        let parent = Design {
            equipment: "chassis_1".into(),
            name: None,
            modules: vec![("engine".into(), "gas".into()), ("gun".into(), "mg".into())],
            upgrades: BTreeMap::from([("eng".to_string(), 1)]),
        };
        let v = VariantDef {
            name: Some("Test".into()),
            equipment: "chassis_1".into(),
            modules: vec![("gun".into(), "empty".into()), ("radio".into(), "radio_1".into())],
            upgrades: vec![("arm".into(), 2)],
            ..Default::default()
        };
        let d = resolve(&parent, &v);
        assert_eq!(d.modules, vec![("engine".to_string(), "gas".to_string()), ("radio".into(), "radio_1".into())]);
        assert_eq!(d.upgrades, BTreeMap::from([("eng".to_string(), 1), ("arm".to_string(), 2)]));
    }
}
