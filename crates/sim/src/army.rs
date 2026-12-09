//! Divisions in the world: their templates, their state between battles, and the army each country starts with.
//!
//! A division is a [`Template`] (its stats, computed once by [`crate::division`]) plus what changes: where it is,
//! strength, organisation, equipment share, experience and its movement order. Battles ([`crate::battle`]) and
//! movement ([`crate::movement`]) read and change these values.
//!
//! **The starting army** comes from each country's order of battle (`oob = "..."` in `history/countries`, files in
//! `history/units`), chosen with the technologies and designs by running the file's start effects and the `if`
//! chains around them with `has_dlc` answered from the DLC present ([`data::country_history::CountryHistory::start`]).
//! What no source gives yet, and is therefore a guess recorded in `docs/CANON.md`, "Divisions at the start":
//!
//! - which equipment fills each needed archetype: the newest (`year`, then name) equipment without module slots that
//!   the country's starting technologies (also those set inside the same DLC `if` blocks) enable without a
//!   condition. Equipment with module slots (the tank chassis of No Step Back, planes, ships) is a frame whose stats
//!   come from a design ([`crate::design`]); a division gets one only where its order of battle names it
//!   (`force_equipment_variants`), and is left out otherwise rather than built from a bare frame;
//! - a division's equipment share: its own `start_equipment_factor`, else the file's, else full;
//! - divisions start at full strength (manpower) and full organisation.
//!
//! Technology, doctrine and country modifiers are not applied to the stats (they need the script layer, M5).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use common::Fixed;
use data::country_history::{StartState, VariantDef};
use data::equipment::EquipmentDef;
use data::provinces::{ProvinceId, ProvinceKind};
use data::{Database, Tag};

use crate::design::{Design, DesignError, default_design, design_stats_in, resolve};
use crate::division::{BattalionStats, Designs, DivisionError, DivisionStats, EquipmentChoice, division_with};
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
    /// Archetypes enabled only by equipment with module slots, which needs a design.
    pub needs_design: BTreeSet<String>,
    /// Every equipment type the starting technologies enable (with or without module slots).
    pub enabled: BTreeSet<String>,
}

/// The equipment a country's divisions start with: for each archetype, the newest equipment (highest `year`, then
/// highest name) without module slots that one of the starting `technologies` (as run by
/// [`data::country_history::CountryHistory::start`]; a later entry for a technology wins) enables without a
/// condition. **Guess**, see the module documentation.
pub fn start_equipment(db: &Database, technologies: &[(String, Fixed)]) -> StartEquipment {
    let mut newest: BTreeMap<String, (Fixed, String)> = BTreeMap::new();
    let mut modular: BTreeSet<String> = BTreeSet::new();
    let mut enabled: BTreeSet<String> = BTreeSet::new();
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
                enabled.insert(name.clone());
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
    StartEquipment { choice, needs_design, enabled }
}

/// The designs countries start with, by owner, equipment type and name, as the definitions they amount to (or why
/// they could not be computed).
pub type StartDesigns = BTreeMap<(Tag, String, String), Result<EquipmentDef, DesignError>>;

/// Runs a country's `create_equipment_variant` effects: a design whose type is not enabled is not created (unless
/// `allow_without_tech`); its parent is the country's earlier design of the same type with the `parent_version`
/// number (versions counted from 1 in creation order, a guess), else the default variant.
fn country_designs(
    db: &Database,
    owner: Tag,
    variants: &[VariantDef],
    enabled: &BTreeSet<String>,
    out: &mut StartDesigns,
) {
    let mut versions: BTreeMap<String, Vec<Design>> = BTreeMap::new();
    for v in variants {
        if !v.allow_without_tech && !enabled.contains(&v.equipment) {
            continue;
        }
        let parent = usize::try_from(v.parent_version)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| versions.get(&v.equipment).and_then(|list| list.get(i)).cloned());
        let parent = match parent {
            Some(p) => Ok(p),
            None => default_design(&db.equipment, &v.equipment),
        };
        let design = parent.map(|p| resolve(&p, v));
        if let Ok(d) = &design {
            versions.entry(v.equipment.clone()).or_default().push(d.clone());
        }
        if let Some(name) = &v.name {
            let stats = design.and_then(|d| design_stats_in(db, &d));
            out.insert((owner, v.equipment.clone(), name.clone()), stats);
        }
    }
}

/// Builds every country's starting army from its order of battle. Countries in `countries` order, divisions in file
/// order; ids count from 1. A division's `force_equipment_variants` puts the named design (of its `creator`, else
/// `owner`, else the division's country) in place of the equipment of that archetype; without a `version_name` it
/// puts that equipment type (its default variant if it takes modules).
pub fn start_army(db: &Database, countries: &[Tag]) -> StartArmy {
    let mut army = StartArmy::default();
    let has_dlc = |name: &str| db.dlc.iter().any(|d| d == name);

    // First every country's start and designs: a division may carry another country's design.
    let mut starts: BTreeMap<Tag, (StartState, StartEquipment)> = BTreeMap::new();
    let mut designs = StartDesigns::new();
    for &country in countries {
        let Some(history) = db.country_history.get(country) else { continue };
        match history.start(&has_dlc) {
            Ok(start) => {
                let equipment = start_equipment(db, &start.technologies);
                country_designs(db, country, &start.variants, &equipment.enabled, &mut designs);
                starts.insert(country, (start, equipment));
            }
            Err(e) => army.issues.push(ArmyIssue {
                country,
                oob: String::new(),
                division: String::new(),
                reason: format!("order of battle unknown: {e}"),
            }),
        }
    }

    let mut next_id = 1u32;
    for &country in countries {
        let Some((start, equipment)) = starts.get(&country) else { continue };
        let Some(oob_name) = start.oob.as_ref() else { continue };
        let issue = |division: String, reason: String| ArmyIssue { country, oob: oob_name.clone(), division, reason };
        let Some(oob) = db.oobs.get(oob_name) else {
            army.issues.push(issue(String::new(), "order of battle not found".to_string()));
            continue;
        };
        // (template name, designs forced) → its id, or why its stats could not be computed.
        let mut made: BTreeMap<(&str, Vec<String>), Result<TemplateId, String>> = BTreeMap::new();
        for (index, def) in oob.divisions.iter().enumerate() {
            let label = def.name.clone().unwrap_or_else(|| format!("#{}", index + 1));
            let mut choice = equipment.choice.clone();
            let mut chosen_designs = Designs::new();
            let mut forced_problem = None;
            for forced in &def.force_equipment_variants {
                // The design belongs to the country that created it: `creator`, else `owner` (AFG_1936_nsb:
                // `owner = AFG creator = FRA version_name = "FT mod. 31"`, a design of France's history).
                let owner =
                    forced.creator.as_deref().or(forced.owner.as_deref()).and_then(Tag::parse).unwrap_or(country);
                let Some(name) = forced.version_name.clone().filter(|n| !n.is_empty()) else {
                    // No design named: the equipment type itself (its default variant if it takes modules).
                    let Some(def) = db.equipment.effective(&forced.equipment) else {
                        forced_problem = Some(format!("forced equipment `{}` does not exist", forced.equipment));
                        continue;
                    };
                    let Some(archetype) = def.text("archetype").map(str::to_string) else { continue };
                    if def.module_slots.is_none() {
                        choice.insert(archetype, forced.equipment.clone());
                        continue;
                    }
                    let key = format!("{}:default", forced.equipment);
                    let stats = default_design(&db.equipment, &forced.equipment).and_then(|d| design_stats_in(db, &d));
                    match stats {
                        Ok(design) => {
                            choice.insert(archetype, key.clone());
                            chosen_designs.insert(key, design);
                        }
                        Err(e) => forced_problem = Some(format!("default design of `{}`: {e}", forced.equipment)),
                    }
                    continue;
                };
                let key = format!("{}:{}:{}", owner.as_str(), forced.equipment, name);
                match designs.get(&(owner, forced.equipment.clone(), name.clone())) {
                    Some(Ok(design)) => {
                        let Some(archetype) = design.text("archetype") else { continue };
                        choice.insert(archetype.to_string(), key.clone());
                        chosen_designs.insert(key, design.clone());
                    }
                    Some(Err(e)) => forced_problem = Some(format!("design {key}: {e}")),
                    None => forced_problem = Some(format!("design {key} was not created at the start")),
                }
            }
            if let Some(reason) = forced_problem {
                army.issues.push(issue(label, reason));
                continue;
            }
            let forced_key: Vec<String> = choice.iter().map(|(a, e)| format!("{a}={e}")).collect();
            let template = made.entry((def.template.as_str(), forced_key)).or_insert_with(|| {
                let Some(t) = oob.templates.iter().find(|t| t.name == def.template) else {
                    return Err(format!("template {:?} is not in the file", def.template));
                };
                match division_with(&db.units, &db.equipment, &chosen_designs, &db.defines, t, &choice) {
                    Ok(stats) => {
                        let id = TemplateId(u32::try_from(army.templates.len()).unwrap_or(u32::MAX));
                        army.templates.push(Template { owner: country, name: t.name.clone(), stats });
                        Ok(id)
                    }
                    Err(DivisionError::NoEquipmentChosen { sub_unit, archetype })
                        if equipment.needs_design.contains(&archetype) =>
                    {
                        Err(format!(
                            "template {:?}: sub-unit `{sub_unit}` needs `{archetype}`, a design with modules, and the \
                             order of battle names none",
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
            self.recovery,
            self.reliability,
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
            self.recovery,
            self.reliability,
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
