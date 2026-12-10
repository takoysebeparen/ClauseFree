//! Production: military factories make land and air equipment on production lines, day by day (milestone M8).
//!
//! **Wiki-only** until an oracle reads the game's production screen (`docs/CANON.md`, "Production"). Sources: the
//! defines (`NProduction`: `BASE_FACTORY_SPEED_MIL = 3.5` "how much hoi3 style IC each factory gives",
//! `BASE_FACTORY_START_EFFICIENCY_FACTOR = 10` and `BASE_FACTORY_MAX_EFFICIENCY_FACTOR = 50` "expressed in %",
//! `BASE_FACTORY_EFFICIENCY_GAIN = 1`, `BASE_FACTORY_EFFICIENCY_BALANCE_FACTOR = 0.1`,
//! `EFFICIENCY_LOSS_PER_UNUSED_DAY = 1` "Daily loss of efficiency for unused factory slots (efficiency is tracked per
//! factory slot in the production line)", `MAX_MIL_FACTORIES_PER_LINE = 150`), the building files (a building with
//! `military_production = 1` is a military factory), the equipment files and their documentation
//! (`common/units/equipment/_documentation.md`: the land, naval and air `type`s, `max_military_factories`), and the
//! community wiki ("Production", read 2026-12-10):
//!
//! - a military factory produces `BASE_FACTORY_SPEED_MIL` of production cost a day, multiplied by its production
//!   efficiency (and by factory output modifiers, none yet);
//! - efficiency starts at `BASE_FACTORY_START_EFFICIENCY_FACTOR` and grows each day by
//!   `0.001 × cap² / current` up to the cap `BASE_FACTORY_MAX_EFFICIENCY_FACTOR`; it is tracked per factory, and a
//!   factory added to a line starts at the base;
//! - lines take factories in their order; a line holds at most `MAX_MIL_FACTORIES_PER_LINE` (or the equipment's
//!   `max_military_factories`).
//!
//! **Guesses** (`docs/CANON.md`): the wiki's `0.001` is `BASE_FACTORY_EFFICIENCY_GAIN ×
//! BASE_FACTORY_EFFICIENCY_BALANCE_FACTOR / 100`; a day's output uses the efficiency before that day's growth;
//! `EFFICIENCY_LOSS_PER_UNUSED_DAY` is in percentage points and an unused slot does not fall below the base; a
//! country uses the military factories of the states it owns and controls; leftover production cost carries over
//! to the next unit.
//!
//! **Knowingly simplified:** every factory runs at the unpowered speed (the energy rules that make a factory
//! "powered", `POWERED_FACTORY_SPEED_MIL = 4.5`, are not documented); no factory output or efficiency modifiers, no
//! strategic resources, consumer goods, licences, conversion or line changes; equipment that needs a design
//! (`module_slots`), naval equipment (dockyards), equipment with a `can_be_produced` trigger and equipment no known
//! technology enables cannot be produced; produced equipment goes to the stockpile and does not reach divisions yet.

use std::collections::BTreeMap;
use std::fmt;

use common::Fixed;
use data::states::StateId;
use data::{Database, Tag};

use crate::hash::{StateHash, StateHasher};
use crate::movement::MissingDefine;
use crate::world::World;
use crate::{Pulse, Rules, System};

/// Equipment `type`s that military factories make: the land and air types of the equipment documentation
/// (`common/units/equipment/_documentation.md`, spelled there `figher` for `fighter`; the files write `fighter`).
/// The naval types are made in dockyards. `train` is not in the documentation; the wiki ("Production") says military
/// factories make railway equipment. Railway guns (`railway_gun`, their own line limit
/// `RAILWAY_GUN_MAX_MIL_FACTORIES_PER_LINE`) and the other undocumented types are left out for now.
pub const MILITARY_FACTORY_TYPES: [&str; 19] = [
    "train",
    "armor",
    "infantry",
    "motorized",
    "mechanized",
    "anti_air",
    "artillery",
    "anti_tank",
    "rocket",
    "support",
    "air_transport",
    "fighter",
    "cas",
    "interceptor",
    "tactical_bomber",
    "strategic_bomber",
    "naval_bomber",
    "missile",
    "suicide",
];

/// What production needs of one equipment a military factory can make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Producible {
    /// `build_cost_ic`: production cost of one unit.
    pub cost: Fixed,
    /// `max_military_factories`, if the equipment limits its lines.
    pub max_factories: Option<i64>,
    /// Technologies that enable it without a condition: one of them must be known.
    pub technologies: Vec<String>,
}

/// The production constants, the military factory buildings and what can be produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionRules {
    /// `BASE_FACTORY_SPEED_MIL`.
    pub factory_output: Fixed,
    /// `BASE_FACTORY_START_EFFICIENCY_FACTOR`, as a share.
    pub start_efficiency: Fixed,
    /// `BASE_FACTORY_MAX_EFFICIENCY_FACTOR`, as a share.
    pub max_efficiency: Fixed,
    /// `BASE_FACTORY_EFFICIENCY_GAIN × BASE_FACTORY_EFFICIENCY_BALANCE_FACTOR / 100` (the guess above).
    pub growth: Fixed,
    /// `EFFICIENCY_LOSS_PER_UNUSED_DAY`, as a share.
    pub unused_loss: Fixed,
    /// `MAX_MIL_FACTORIES_PER_LINE`.
    pub max_per_line: i64,
    /// Buildings with `military_production = 1`, sorted.
    pub factory_buildings: Vec<String>,
    pub equipment: BTreeMap<String, Producible>,
}

impl ProductionRules {
    pub fn from_database(db: &Database) -> Result<ProductionRules, MissingDefine> {
        let number = |path: &str| db.defines.number(path).ok_or_else(|| MissingDefine(path.to_string()));
        let percent = |path: &str| number(path).map(|v| v.checked_div(Fixed::from_int(100)).unwrap_or(Fixed::ZERO));
        let gain = number("NDefines.NProduction.BASE_FACTORY_EFFICIENCY_GAIN")?;
        let balance = number("NDefines.NProduction.BASE_FACTORY_EFFICIENCY_BALANCE_FACTOR")?;
        let factory_buildings = factory_buildings(db);
        let mut enabled_by: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for tech in &db.technologies.list {
            for unlock in tech.enable_equipments.iter().filter(|u| !u.conditional) {
                for name in &unlock.names {
                    let list = enabled_by.entry(name.as_str()).or_default();
                    if !list.contains(&tech.name) {
                        list.push(tech.name.clone());
                    }
                }
            }
        }
        let mut equipment = BTreeMap::new();
        for (name, technologies) in enabled_by {
            let Some(eq) = db.equipment.effective(name) else { continue };
            let land_or_air =
                !eq.types.is_empty() && eq.types.iter().all(|t| MILITARY_FACTORY_TYPES.contains(&t.as_str()));
            let Some(cost) = eq.number("build_cost_ic").filter(|c| *c > Fixed::ZERO) else { continue };
            if eq.is_archetype()
                || eq.flag("is_buildable") == Some(false)
                || eq.module_slots.is_some()
                || eq.has_script("can_be_produced")
                || !land_or_air
            {
                continue;
            }
            let max_factories = eq.number("max_military_factories").map(|n| n.trunc());
            equipment.insert(name.to_string(), Producible { cost, max_factories, technologies });
        }
        Ok(ProductionRules {
            factory_output: number("NDefines.NProduction.BASE_FACTORY_SPEED_MIL")?,
            start_efficiency: percent("NDefines.NProduction.BASE_FACTORY_START_EFFICIENCY_FACTOR")?,
            max_efficiency: percent("NDefines.NProduction.BASE_FACTORY_MAX_EFFICIENCY_FACTOR")?,
            growth: (gain * balance).checked_div(Fixed::from_int(100)).unwrap_or(Fixed::ZERO),
            unused_loss: percent("NDefines.NProduction.EFFICIENCY_LOSS_PER_UNUSED_DAY")?,
            max_per_line: number("NDefines.NProduction.MAX_MIL_FACTORIES_PER_LINE")?.trunc(),
            factory_buildings,
            equipment,
        })
    }

    /// The most factories a line of `equipment` may hold.
    pub fn line_limit(&self, equipment: &str) -> i64 {
        let own = self.equipment.get(equipment).and_then(|p| p.max_factories);
        own.map_or(self.max_per_line, |m| m.min(self.max_per_line)).max(0)
    }

    /// One day's growth of a factory at `efficiency`, capped.
    pub fn grown(&self, efficiency: Fixed) -> Fixed {
        let cap = self.max_efficiency;
        let step = (self.growth * cap * cap).checked_div(efficiency).unwrap_or(cap);
        (efficiency + step).min(cap).max(efficiency)
    }
}

/// One production line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub equipment: String,
    /// Factories asked for.
    pub factories: i64,
    /// Efficiency of each factory slot of the line (as many as asked for, up to the line's limit).
    pub efficiency: Vec<Fixed>,
    /// Production cost done towards the next unit.
    pub progress: Fixed,
    /// Factories it had on the last day.
    pub assigned: i64,
}

/// A country's production.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CountryProduction {
    /// In priority order: earlier lines take factories first.
    pub lines: Vec<Line>,
    /// Units produced and not used yet, by equipment.
    pub stockpile: BTreeMap<String, i64>,
}

/// Why a production line cannot be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CannotProduce {
    /// Not equipment a military factory can make (see the module documentation).
    NotProducible,
    /// No technology the country knows enables it.
    NotEnabled,
}

impl fmt::Display for CannotProduce {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CannotProduce::NotProducible => write!(f, "military factories cannot make it yet"),
            CannotProduce::NotEnabled => write!(f, "no known technology enables it"),
        }
    }
}

impl Line {
    /// A new line of `factories` (at least 0, at most the line limit) at base efficiency.
    pub fn new(rules: &ProductionRules, equipment: &str, factories: i64) -> Line {
        let mut line = Line {
            equipment: equipment.to_string(),
            factories: 0,
            efficiency: Vec::new(),
            progress: Fixed::ZERO,
            assigned: 0,
        };
        line.set_factories(rules, factories);
        line
    }

    /// Asks for `factories`; new slots start at base efficiency, removed slots are dropped from the end.
    pub fn set_factories(&mut self, rules: &ProductionRules, factories: i64) {
        let n = factories.clamp(0, rules.line_limit(&self.equipment));
        self.factories = n;
        let n = usize::try_from(n).unwrap_or(0);
        self.efficiency.resize(n, rules.start_efficiency);
    }
}

impl CountryProduction {
    /// Whether a country that knows the technologies `known` may open a line of `equipment`.
    pub fn can_produce(
        rules: &ProductionRules,
        known: &dyn Fn(&str) -> bool,
        equipment: &str,
    ) -> Result<(), CannotProduce> {
        let p = rules.equipment.get(equipment).ok_or(CannotProduce::NotProducible)?;
        if p.technologies.iter().any(|t| known(t)) { Ok(()) } else { Err(CannotProduce::NotEnabled) }
    }

    /// One day with `available` military factories: lines take them in order, each used factory adds its output
    /// to its line and grows its efficiency; unused slots lose efficiency.
    pub fn day(&mut self, rules: &ProductionRules, available: i64) {
        let mut left = available.max(0);
        for line in &mut self.lines {
            let assigned = line.factories.min(left);
            left -= assigned;
            line.assigned = assigned;
            let used = usize::try_from(assigned).unwrap_or(0);
            let mut output = Fixed::ZERO;
            for (i, eff) in line.efficiency.iter_mut().enumerate() {
                if i < used {
                    output += rules.factory_output * *eff;
                    *eff = rules.grown(*eff);
                } else {
                    *eff = (*eff - rules.unused_loss).max(rules.start_efficiency);
                }
            }
            line.progress += output;
            let Some(cost) = rules.equipment.get(&line.equipment).map(|p| p.cost).filter(|c| *c > Fixed::ZERO) else {
                continue;
            };
            let units = line.progress.checked_div(cost).map_or(0, |u| u.trunc());
            if units > 0 {
                line.progress -= cost * Fixed::from_int(units);
                *self.stockpile.entry(line.equipment.clone()).or_insert(0) += units;
            }
        }
    }
}

/// The military factories of every state at the start: the levels its history gives buildings with
/// `military_production` (levels inside an `allowed` trigger are left out until the script VM can decide them).
pub fn start_factories(db: &Database, factory_buildings: &[String]) -> BTreeMap<StateId, i64> {
    let mut out = BTreeMap::new();
    for (id, def) in &db.states.by_id {
        let n: i64 = def
            .history
            .buildings
            .state
            .iter()
            .filter(|b| !b.conditional && factory_buildings.contains(&b.building))
            .map(|b| b.level.max(0))
            .sum();
        if n > 0 {
            out.insert(*id, n);
        }
    }
    out
}

/// The buildings with `military_production`, sorted (also in [`ProductionRules::factory_buildings`]).
pub fn factory_buildings(db: &Database) -> Vec<String> {
    let mut list: Vec<String> = db
        .buildings
        .list
        .iter()
        .filter(|b| b.number("military_production").is_some_and(|v| v > Fixed::ZERO))
        .map(|b| b.name.clone())
        .collect();
    list.sort();
    list.dedup();
    list
}

/// Military factories each country can use: those of the states it owns and controls.
pub fn available_factories(world: &World) -> BTreeMap<Tag, i64> {
    let mut out: BTreeMap<Tag, i64> = BTreeMap::new();
    for (state, n) in &world.military_factories {
        let Some(control) = world.states.get(state) else { continue };
        if let (Some(owner), Some(controller)) = (control.owner, control.controller)
            && owner == controller
        {
            *out.entry(owner).or_insert(0) += n;
        }
    }
    out
}

/// One day of production for every country, in tag order. Daily.
#[derive(Debug, Default)]
pub struct Producing;

impl System for Producing {
    fn name(&self) -> &str {
        "production"
    }

    fn pulse(&self) -> Pulse {
        Pulse::Daily
    }

    fn run(&self, world: &mut World, rules: &Rules) {
        let Some(production) = rules.production.as_ref() else { return };
        let available = available_factories(world);
        for (tag, country) in &mut world.production {
            country.day(production, available.get(tag).copied().unwrap_or(0));
        }
    }
}

impl StateHash for Line {
    fn hash_into(&self, h: &mut StateHasher) {
        self.equipment.hash_into(h);
        self.factories.hash_into(h);
        self.efficiency.hash_into(h);
        self.progress.hash_into(h);
        self.assigned.hash_into(h);
    }
}

impl StateHash for CountryProduction {
    fn hash_into(&self, h: &mut StateHasher) {
        self.lines.hash_into(h);
        self.stockpile.hash_into(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(s: &str) -> Fixed {
        Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
    }

    fn rules() -> ProductionRules {
        let mut equipment = BTreeMap::new();
        equipment.insert(
            "rifle".to_string(),
            Producible { cost: f("0.5"), max_factories: None, technologies: vec!["rifles".into()] },
        );
        equipment.insert(
            "gun".to_string(),
            Producible { cost: f("10"), max_factories: Some(5), technologies: vec!["guns".into()] },
        );
        ProductionRules {
            factory_output: f("3.5"),
            start_efficiency: f("0.1"),
            max_efficiency: f("0.5"),
            growth: f("0.001"),
            unused_loss: f("0.01"),
            max_per_line: 150,
            factory_buildings: vec!["arms".into()],
            equipment,
        }
    }

    #[test]
    fn efficiency_grows_by_the_wiki_formula() {
        let r = rules();
        // 0.001 × 0.5² / 0.1 = 0.0025 a day at the start.
        assert_eq!(r.grown(f("0.1")), f("0.1025"));
        // Near the cap the step is about 0.0005 and the cap holds.
        assert_eq!(r.grown(f("0.4999")), f("0.5"));
        assert_eq!(r.grown(f("0.5")), f("0.5"));
    }

    #[test]
    fn a_line_produces_with_its_efficiency() {
        let r = rules();
        let mut c = CountryProduction { lines: vec![Line::new(&r, "rifle", 2)], ..Default::default() };
        c.day(&r, 10);
        // 2 × 3.5 × 0.1 = 0.7 of cost: one rifle (0.5), 0.2 left.
        assert_eq!(c.stockpile["rifle"], 1);
        assert_eq!(c.lines[0].progress, f("0.2"));
        assert_eq!(c.lines[0].efficiency, vec![f("0.1025"), f("0.1025")]);
        c.day(&r, 10);
        // 0.2 + 2 × 3.5 × 0.1025 = 0.9175: one more, 0.4175 left.
        assert_eq!(c.stockpile["rifle"], 2);
        assert_eq!(c.lines[0].progress, f("0.4175"));
    }

    #[test]
    fn lines_take_factories_in_order_and_idle_slots_decay() {
        let r = rules();
        let mut c =
            CountryProduction { lines: vec![Line::new(&r, "rifle", 3), Line::new(&r, "gun", 9)], ..Default::default() };
        assert_eq!(c.lines[1].factories, 5, "the equipment's max_military_factories");
        c.lines[1].efficiency = vec![f("0.3"); 5];
        c.day(&r, 5);
        assert_eq!((c.lines[0].assigned, c.lines[1].assigned), (3, 2));
        assert!(c.lines[1].efficiency[0] > f("0.3"));
        assert_eq!(c.lines[1].efficiency[2], f("0.29"), "unused: one point less");
        c.lines[1].efficiency[4] = f("0.105");
        c.day(&r, 0);
        assert_eq!(c.lines[1].efficiency[4], f("0.1"), "not below the base");
    }

    #[test]
    fn production_needs_a_known_technology() {
        let r = rules();
        let known = |t: &str| t == "rifles";
        assert_eq!(CountryProduction::can_produce(&r, &known, "rifle"), Ok(()));
        assert_eq!(CountryProduction::can_produce(&r, &known, "gun"), Err(CannotProduce::NotEnabled));
        assert_eq!(CountryProduction::can_produce(&r, &known, "ship"), Err(CannotProduce::NotProducible));
    }
}
