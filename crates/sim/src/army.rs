//! Divisions in the world: their templates, their state between battles, and the army each country starts with.
//!
//! A division is a [`Template`] (its stats, computed once by [`crate::division`]) plus what changes: where it is,
//! strength, organisation, equipment share, experience and its movement order. Battles ([`crate::battle`]) and
//! movement ([`crate::movement`]) read and change these values.
//!
//! **The starting army** comes from each country's order of battle (`oob = "..."` in `history/countries`, files in
//! `history/units`), chosen by running the file's `set_oob` effects and the `if` chains around them with `has_dlc`
//! answered from the DLC present ([`data::country_history::CountryHistory::start_oob`]). What no source gives yet,
//! and is therefore a guess recorded in `docs/CANON.md`, "Divisions at the start":
//!
//! - which equipment fills each needed archetype: the newest (`year`, then name) equipment that the country's
//!   starting technologies (also those set inside the same DLC `if` blocks) enable without a condition. Equipment
//!   with module slots (the tank chassis of No Step Back, planes, ships) is a frame whose stats come from the modules
//!   of a design (`create_equipment_variant`); designs and module arithmetic are not modelled yet, so it is never
//!   chosen, and divisions that need it are left out with that reason rather than built from a bare frame;
//! - a division's equipment share: its own `start_equipment_factor`, else the file's, else full;
//! - divisions start at full strength (manpower) and full organisation.
//!
//! Technology, doctrine and country modifiers are not applied to the stats (they need the script layer, M5).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use common::Fixed;
use data::provinces::{ProvinceId, ProvinceKind};
use data::{Database, Tag};

use crate::division::{BattalionStats, DivisionError, DivisionStats, EquipmentChoice, division};
use crate::hash::{StateHash, StateHasher};
use crate::movement::Movement;

/// A division, by a number given at creation and never reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DivisionId(pub u32);

/// A division template, by its index in [`crate::World::templates`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TemplateId(pub u32);

impl fmt::Display for DivisionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "division {}", self.0)
    }
}

/// A division template of one country, with the stats its divisions have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub owner: Tag,
    pub name: String,
    pub stats: DivisionStats,
}

/// One division and its changing state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Division {
    pub owner: Tag,
    /// The name the order of battle gives, if any (ordered names need the name lists and are not resolved yet).
    pub name: Option<String>,
    pub template: TemplateId,
    pub location: ProvinceId,
    /// Strength (HP) left; full is the template's `hp`.
    pub strength: Fixed,
    pub organisation: Fixed,
    /// Share of the full equipment the division has (0..=1).
    pub equipment: Fixed,
    /// 0..=1.
    pub experience: Fixed,
    /// Where it is going, if anywhere.
    pub movement: Option<Movement>,
}

impl Division {
    /// Whether it is falling back after a lost battle (it then neither attacks nor defends).
    pub fn retreating(&self) -> bool {
        self.movement.as_ref().is_some_and(|m| m.retreat)
    }

    /// The province it is moving into next, if it is moving.
    pub fn next_province(&self) -> Option<ProvinceId> {
        self.movement.as_ref().and_then(|m| m.path.first().copied())
    }
}

/// Why a division of an order of battle was not created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArmyIssue {
    pub country: Tag,
    /// The order of battle (file name without extension).
    pub oob: String,
    /// The division's name, or its position in the file.
    pub division: String,
    pub reason: String,
}

impl fmt::Display for ArmyIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {}: {}", self.country.as_str(), self.oob, self.division, self.reason)
    }
}

/// The army every country starts with.
#[derive(Debug, Clone, Default)]
pub struct StartArmy {
    pub templates: Vec<Template>,
    pub divisions: BTreeMap<DivisionId, Division>,
    /// Divisions that could not be created, and why.
    pub issues: Vec<ArmyIssue>,
}

/// The equipment a country's divisions start with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartEquipment {
    pub choice: EquipmentChoice,
    /// Archetypes enabled only by equipment with module slots, which needs a design (not modelled yet).
    pub needs_design: BTreeSet<String>,
}

/// The equipment a country's divisions start with: for each archetype, the newest equipment (highest `year`, then
/// highest name) without module slots that one of the starting `technologies` (as run by
/// [`data::country_history::CountryHistory::start`]; a later entry for a technology wins) enables without a
/// condition. **Guess**, see the module documentation.
pub fn start_equipment(db: &Database, technologies: &[(String, Fixed)]) -> StartEquipment {
    let mut newest: BTreeMap<String, (Fixed, String)> = BTreeMap::new();
    let mut modular: BTreeSet<String> = BTreeSet::new();
    let mut levels: BTreeMap<&str, Fixed> = BTreeMap::new();
    for (tech, level) in technologies {
        levels.insert(tech.as_str(), *level);
    }
    for (tech, level) in levels {
        if level <= Fixed::ZERO {
            continue;
        }
        let Some(def) = db.technologies.get(tech) else { continue };
        for unlock in def.enable_equipments.iter().filter(|u| !u.conditional) {
            for name in &unlock.names {
                let Some(eq) = db.equipment.effective(name) else { continue };
                let Some(archetype) = eq.text("archetype") else { continue };
                if eq.module_slots.is_some() {
                    modular.insert(archetype.to_string());
                    continue;
                }
                let year = eq.number("year").unwrap_or(Fixed::ZERO);
                let candidate = (year, name.clone());
                let entry = newest.entry(archetype.to_string()).or_insert_with(|| candidate.clone());
                if candidate > *entry {
                    *entry = candidate;
                }
            }
        }
    }
    let needs_design = modular.into_iter().filter(|a| !newest.contains_key(a)).collect();
    let choice = newest.into_iter().map(|(archetype, (_, name))| (archetype, name)).collect();
    StartEquipment { choice, needs_design }
}

/// Builds every country's starting army from its order of battle. Countries in `countries` order, divisions in file
/// order; ids count from 1.
pub fn start_army(db: &Database, countries: &[Tag]) -> StartArmy {
    let mut army = StartArmy::default();
    let mut next_id = 1u32;
    let has_dlc = |name: &str| db.dlc.iter().any(|d| d == name);
    for &country in countries {
        let Some(history) = db.country_history.get(country) else { continue };
        let start = match history.start(&has_dlc) {
            Ok(start) => start,
            Err(e) => {
                army.issues.push(ArmyIssue {
                    country,
                    oob: String::new(),
                    division: String::new(),
                    reason: format!("order of battle unknown: {e}"),
                });
                continue;
            }
        };
        let Some(oob_name) = start.oob.as_ref() else { continue };
        let issue = |division: String, reason: String| ArmyIssue { country, oob: oob_name.clone(), division, reason };
        let Some(oob) = db.oobs.get(oob_name) else {
            army.issues.push(issue(String::new(), "order of battle not found".to_string()));
            continue;
        };
        let StartEquipment { choice, needs_design } = start_equipment(db, &start.technologies);
        // Template name → its id, or why its stats could not be computed.
        let mut made: BTreeMap<&str, Result<TemplateId, String>> = BTreeMap::new();
        for (index, def) in oob.divisions.iter().enumerate() {
            let label = def.name.clone().unwrap_or_else(|| format!("#{}", index + 1));
            let template = made.entry(def.template.as_str()).or_insert_with(|| {
                let Some(t) = oob.templates.iter().find(|t| t.name == def.template) else {
                    return Err(format!("template {:?} is not in the file", def.template));
                };
                match division(&db.units, &db.equipment, &db.defines, t, &choice) {
                    Ok(stats) => {
                        let id = TemplateId(u32::try_from(army.templates.len()).unwrap_or(u32::MAX));
                        army.templates.push(Template { owner: country, name: t.name.clone(), stats });
                        Ok(id)
                    }
                    Err(DivisionError::NoEquipmentChosen { sub_unit, archetype }) if needs_design.contains(&archetype) => {
                        Err(format!(
                            "template {:?}: sub-unit `{sub_unit}` needs `{archetype}`, a design with modules                              (equipment variants and module stats are not modelled yet)",
                            t.name
                        ))
                    }
                    Err(e) => Err(format!("template {:?}: {e}", t.name)),
                }
            });
            let template = match template {
                Ok(id) => *id,
                Err(reason) => {
                    army.issues.push(issue(label, reason.clone()));
                    continue;
                }
            };
            let location = match def.location {
                Some(p) if db.provinces.get(p).is_some_and(|d| d.kind == ProvinceKind::Land) => p,
                Some(p) => {
                    army.issues.push(issue(label, format!("location {} is not a land province", p.0)));
                    continue;
                }
                None => {
                    army.issues.push(issue(label, "no location".to_string()));
                    continue;
                }
            };
            let Some(stats) = army.templates.get(template.0 as usize).map(|t| &t.stats) else { continue };
            let equipment = def
                .start_equipment_factor
                .or(oob.start_equipment_factor)
                .unwrap_or(Fixed::ONE)
                .clamp(Fixed::ZERO, Fixed::ONE);
            let division = Division {
                owner: country,
                name: def.name.clone(),
                template,
                location,
                strength: stats.hp,
                organisation: stats.organisation,
                equipment,
                experience: def.start_experience_factor.unwrap_or(Fixed::ZERO).clamp(Fixed::ZERO, Fixed::ONE),
                movement: None,
            };
            army.divisions.insert(DivisionId(next_id), division);
            next_id = next_id.saturating_add(1);
        }
    }
    army
}

impl StateHash for DivisionId {
    fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(self.0);
    }
}

impl StateHash for TemplateId {
    fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(self.0);
    }
}

impl StateHash for BattalionStats {
    fn hash_into(&self, h: &mut StateHasher) {
        self.sub_unit.hash_into(h);
        for v in [
            self.soft_attack,
            self.hard_attack,
            self.air_attack,
            self.defense,
            self.breakthrough,
            self.piercing,
            self.armor,
            self.hardness,
            self.hp,
            self.organisation,
            self.combat_width,
            self.manpower,
            self.suppression,
            self.recon,
            self.entrenchment,
            self.initiative,
            self.weight,
            self.supply_consumption,
        ] {
            v.hash_into(h);
        }
        self.speed.hash_into(h);
        self.affects_speed.hash_into(h);
    }
}

impl StateHash for DivisionStats {
    fn hash_into(&self, h: &mut StateHasher) {
        for v in [
            self.soft_attack,
            self.hard_attack,
            self.air_attack,
            self.defense,
            self.breakthrough,
            self.piercing,
            self.armor,
            self.hardness,
            self.hp,
            self.organisation,
            self.combat_width,
            self.manpower,
            self.suppression,
            self.recon,
            self.entrenchment,
            self.initiative,
            self.weight,
            self.supply_consumption,
        ] {
            v.hash_into(h);
        }
        self.speed.hash_into(h);
        self.battalions.hash_into(h);
    }
}

impl StateHash for Template {
    fn hash_into(&self, h: &mut StateHasher) {
        self.owner.hash_into(h);
        self.name.hash_into(h);
        self.stats.hash_into(h);
    }
}

impl StateHash for Division {
    fn hash_into(&self, h: &mut StateHasher) {
        self.owner.hash_into(h);
        self.name.hash_into(h);
        self.template.hash_into(h);
        self.location.hash_into(h);
        self.strength.hash_into(h);
        self.organisation.hash_into(h);
        self.equipment.hash_into(h);
        self.experience.hash_into(h);
        self.movement.hash_into(h);
    }
}
