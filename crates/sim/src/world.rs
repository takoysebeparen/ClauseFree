//! The world state: everything that the simulation evolves, and nothing else.
//!
//! State is plain data in ordered containers (`BTreeMap`, sorted `Vec`) indexed by stable ids, so iteration order is
//! defined and the hash is reproducible. It grows system by system; for now it holds the clock, the generator, the
//! political map at the start date (who owns and who controls each state and each land province), the wars, the
//! divisions with their templates, the battles being fought, each country's research and its production with the military factories.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use common::Fixed;
use data::provinces::ProvinceId;
use data::states::StateId;
use data::{Database, Date, Tag};

use crate::army::{ArmyIssue, Division, DivisionId, Template, start_army};
use crate::battle::Battle;
use crate::hash::{StateHash, StateHasher, hash_of};
use crate::production::{
    CountryProduction, ProductionRules, available_factories, factory_buildings, start_factories, start_production,
};
use crate::research::{CountryResearch, start_research};
use crate::rng::Rng;
use crate::supply::{StoredSupply, start_store};
use crate::time::{GameTime, TimeError};

/// The define that holds the start date of a new game.
pub const START_DATE_DEFINE: &str = "NDefines.NGame.START_DATE";

/// The define that holds the research slots of a country whose history sets none.
pub const BASE_RESEARCH_SLOTS_DEFINE: &str = "NDefines.NCountry.BASE_RESEARCH_SLOTS";

/// Owner and controller of one state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateControl {
    pub owner: Option<Tag>,
    pub controller: Option<Tag>,
}

impl StateHash for StateControl {
    fn hash_into(&self, h: &mut StateHasher) {
        self.owner.hash_into(h);
        self.controller.hash_into(h);
    }
}

/// The simulated world.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct World {
    /// The last simulated hour.
    pub time: GameTime,
    pub rng: Rng,
    /// Every country tag, sorted.
    pub countries: Vec<Tag>,
    pub states: BTreeMap<StateId, StateControl>,
    /// Who controls each land province. Starts as the controller of the province's state; changes when a division
    /// takes it ([`crate::movement`]). The state controllers above do not follow it yet.
    pub province_control: BTreeMap<ProvinceId, Tag>,
    /// Pairs of countries at war, each pair sorted ([`war_key`]). Placeholder: no war goals, sides or factions.
    pub wars: BTreeSet<(Tag, Tag)>,
    /// Division templates, indexed by [`crate::army::TemplateId`].
    pub templates: Vec<Template>,
    pub divisions: BTreeMap<DivisionId, Division>,
    /// Battles by the province defended.
    pub battles: BTreeMap<ProvinceId, Battle>,
    /// Each country's research ([`crate::research`]).
    pub research: BTreeMap<Tag, CountryResearch>,
    /// Military factories of each state that has any ([`crate::production`]).
    pub military_factories: BTreeMap<StateId, i64>,
    /// Each country's production lines and stockpile ([`crate::production`]).
    pub production: BTreeMap<Tag, CountryProduction>,
    /// The fraction of its supply demand each division gets (0..=1), recomputed every hour ([`crate::supply`]).
    pub supply: BTreeMap<DivisionId, Fixed>,
    /// The hub supply each country has in each province, recomputed every day ([`crate::supply::HubSupply`]).
    pub hub_supply: BTreeMap<Tag, BTreeMap<ProvinceId, Fixed>>,
    /// The supply each division has stored, in hours ([`crate::supply::StoredSupply`]; oracle O12).
    pub supply_store: BTreeMap<DivisionId, StoredSupply>,
}

/// The key of a war between `a` and `b` in [`World::wars`].
pub fn war_key(a: Tag, b: Tag) -> (Tag, Tag) {
    if a <= b { (a, b) } else { (b, a) }
}

/// How to build the starting world.
#[derive(Debug, Clone, Default)]
pub struct Setup {
    /// Seed of the world's generator.
    pub seed: u64,
    /// Start date; `None` uses the `NDefines.NGame.START_DATE` define.
    pub start: Option<Date>,
}

/// Why the starting world could not be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupError {
    /// No start date was given and the define is missing or not a string.
    MissingStartDate,
    /// The start date text does not parse.
    BadStartDate(String),
    /// The start date does not exist in the calendar.
    InvalidStartDate(TimeError),
}

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SetupError::MissingStartDate => write!(f, "no start date given and {START_DATE_DEFINE} is not set"),
            SetupError::BadStartDate(text) => write!(f, "start date {text:?} does not parse"),
            SetupError::InvalidStartDate(e) => write!(f, "start date: {e}"),
        }
    }
}

impl std::error::Error for SetupError {}

impl World {
    /// An empty world at `time`.
    pub fn empty(time: GameTime, seed: u64) -> World {
        World {
            time,
            rng: Rng::new(seed, 0),
            countries: Vec::new(),
            states: BTreeMap::new(),
            province_control: BTreeMap::new(),
            wars: BTreeSet::new(),
            templates: Vec::new(),
            divisions: BTreeMap::new(),
            battles: BTreeMap::new(),
            research: BTreeMap::new(),
            military_factories: BTreeMap::new(),
            production: BTreeMap::new(),
            supply: BTreeMap::new(),
            hub_supply: BTreeMap::new(),
            supply_store: BTreeMap::new(),
        }
    }

    /// The world at the start date, from loaded definitions.
    ///
    /// Only the undated part of state history is applied, which is the 1936 start of the base game. Dated history
    /// blocks (later bookmarks) are applied once the script layer can run effects.
    ///
    /// **Guess (see `docs/CANON.md`, "Start of a game"):** a state whose history names an owner but no controller is
    /// controlled by its owner.
    ///
    /// Every country gets the army of its order of battle ([`crate::army::start_army`]); divisions that cannot be
    /// built are left out (see [`World::from_database_reported`]), and its starting technologies and research slots
    /// ([`crate::research::start_research`]), the military factories of the states' history
    /// ([`crate::production::start_factories`]) and the production lines of its orders of battle
    /// ([`crate::production::start_production`]) after one day of production (oracle O8). No war is running.
    pub fn from_database(db: &Database, setup: &Setup) -> Result<World, SetupError> {
        World::from_database_reported(db, setup).map(|(world, _)| world)
    }

    /// [`World::from_database`], also returning the divisions of the orders of battle that were left out and why.
    pub fn from_database_reported(db: &Database, setup: &Setup) -> Result<(World, Vec<ArmyIssue>), SetupError> {
        let start = match setup.start {
            Some(date) => date,
            None => {
                let text = db.defines.string(START_DATE_DEFINE).ok_or(SetupError::MissingStartDate)?;
                Date::parse(text).ok_or_else(|| SetupError::BadStartDate(text.to_string()))?
            }
        };
        let time = GameTime::from_date(start).map_err(SetupError::InvalidStartDate)?;
        let mut world = World::empty(time, setup.seed);
        let countries: BTreeSet<Tag> = db.countries.by_tag.keys().copied().collect();
        world.countries = countries.into_iter().collect();
        let has_dlc = |name: &str| db.dlc.iter().any(|d| d == name);
        for (id, def) in &db.states.by_id {
            // The dated blocks up to the start run too (a trigger we cannot evaluate leaves the undated history).
            let undated = (def.history.owner, def.history.controller.or(def.history.owner));
            let (owner, controller) = def.history.control_at(start, &has_dlc).unwrap_or(undated);
            world.states.insert(*id, StateControl { owner, controller });
            if let Some(c) = controller {
                for p in &def.provinces {
                    world.province_control.insert(*p, c);
                }
            }
        }
        // Oracle O8: only countries that exist (own a state) get the army and production lines of their orders of
        // battle; the start save has none for the countries to be released (CSA, SER, ...), whose histories set
        // orders of battle too.
        let existing: Vec<Tag> = world.countries.iter().copied().filter(|t| world.owns_a_state(*t)).collect();
        let army = start_army(db, &existing);
        world.templates = army.templates;
        world.divisions = army.divisions;
        world.supply_store = start_store(db, world.divisions.keys().copied());
        // Without the define a country whose history sets no slots has none.
        let base_slots = db.defines.number(BASE_RESEARCH_SLOTS_DEFINE).map_or(0, |n| n.trunc());
        world.research = start_research(db, base_slots, &world.countries);
        world.military_factories = start_factories(db, &factory_buildings(db));
        world.production = world.countries.iter().map(|t| (*t, CountryProduction::default())).collect();
        if let Ok(rules) = ProductionRules::from_database(db) {
            world.production.extend(start_production(db, &rules, &existing).0);
            // Oracle O8: the save of the start (1 January 12:00) already shows one day of production.
            let available = available_factories(&world);
            for (tag, country) in &mut world.production {
                country.day(&rules, available.get(tag).copied().unwrap_or(0));
            }
        }
        Ok((world, army.issues))
    }

    pub fn has_country(&self, tag: Tag) -> bool {
        self.countries.binary_search(&tag).is_ok()
    }

    /// Whether `tag` owns at least one state.
    pub fn owns_a_state(&self, tag: Tag) -> bool {
        self.states.values().any(|s| s.owner == Some(tag))
    }

    /// Whether `a` and `b` are at war with each other.
    pub fn at_war(&self, a: Tag, b: Tag) -> bool {
        a != b && self.wars.contains(&war_key(a, b))
    }

    /// The hash of the whole world state.
    pub fn hash(&self) -> u64 {
        hash_of(self)
    }
}

impl StateHash for World {
    fn hash_into(&self, h: &mut StateHasher) {
        self.time.hash_into(h);
        self.rng.hash_into(h);
        self.countries.hash_into(h);
        self.states.hash_into(h);
        self.province_control.hash_into(h);
        self.wars.hash_into(h);
        self.templates.hash_into(h);
        self.divisions.hash_into(h);
        self.battles.hash_into(h);
        self.research.hash_into(h);
        self.military_factories.hash_into(h);
        self.production.hash_into(h);
        self.supply.hash_into(h);
        self.hub_supply.hash_into(h);
        self.supply_store.hash_into(h);
    }
}
