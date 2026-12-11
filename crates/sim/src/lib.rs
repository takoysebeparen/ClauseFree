//! Deterministic, headless world simulation.
//!
//! The simulation advances in whole hours. Each step:
//!
//! 1. advances the clock by one hour;
//! 2. executes the commands due at that hour, in queue order (see [`command`]);
//! 3. runs the systems of every pulse that starts at that hour: hourly, then daily, monthly, yearly; within a pulse,
//!    systems run in the order they were added.
//!
//! The order of steps 2 and 3, and of the pulses, is our choice (see `docs/CANON.md`, "Clock pulses"); the
//! original's order is unmeasured.
//!
//! Rules that keep it deterministic: no floating point, no wall clock, no unordered iteration, one seeded generator
//! in the world state, and systems without hidden state (they receive `&self`, so everything they remember lives in
//! the [`World`], where it is hashed and saved).
//!
//! ```
//! use sim::{Simulation, World, time::GameTime};
//!
//! let mut sim = Simulation::new(World::empty(GameTime(0), 42));
//! sim.run_days(30);
//! println!("{} {:016x}", sim.world().time, sim.hash());
//! ```

pub mod army;
pub mod battle;
pub mod command;
pub mod control;
pub mod design;
pub mod division;
pub mod hash;
pub mod land_combat;
pub mod movement;
pub mod organisation;
pub mod parallel;
pub mod production;
pub mod research;
pub mod rng;
pub mod rules;
pub mod supply;
pub mod time;
pub mod world;

pub use command::{Command, CommandKind, Issuer};
pub use rules::{Rules, RulesReport};
pub use world::{Setup, SetupError, World};

use command::{CommandQueue, Executed, Outcome, Rejection, SubmitError};
use time::{GameTime, HOURS_PER_DAY};

/// When a system runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Pulse {
    Hourly,
    Daily,
    Monthly,
    Yearly,
}

/// A piece of simulation logic. It must keep all its state in the [`World`]; it may read the [`Rules`].
pub trait System: Send + Sync {
    /// A short name for logs and profiling.
    fn name(&self) -> &str;
    fn pulse(&self) -> Pulse;
    fn run(&self, world: &mut World, rules: &Rules);
}

/// The systems of the playable slice, in the order they run each hour: movement (which opens battles), land combat,
/// then organisation regain; once a day research, then production (so a technology finished that day can be
/// produced the next). The order is our choice; the original's is unmeasured.
pub fn slice_systems() -> Vec<Box<dyn System>> {
    vec![
        Box::new(supply::HubSupply),
        Box::new(supply::Supplying),
        Box::new(movement::Marching),
        Box::new(battle::LandCombat),
        Box::new(organisation::OrgRegain),
        Box::new(research::Researching),
        Box::new(production::Producing),
    ]
}

/// What one step did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepReport {
    pub time: GameTime,
    pub commands: usize,
    pub rejected: usize,
    pub new_day: bool,
    pub new_month: bool,
    pub new_year: bool,
}

/// The world plus the machinery that advances it.
pub struct Simulation {
    world: World,
    rules: Rules,
    queue: CommandQueue,
    systems: Vec<Box<dyn System>>,
    log: Vec<Executed>,
}

impl Simulation {
    /// A simulation without combat, movement or provinces ([`Rules::default`]).
    pub fn new(world: World) -> Simulation {
        Simulation::with_rules(world, Rules::default())
    }

    pub fn with_rules(world: World, rules: Rules) -> Simulation {
        Simulation { world, rules, queue: CommandQueue::default(), systems: Vec::new(), log: Vec::new() }
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    /// Adds a system; systems of the same pulse run in the order they were added.
    pub fn add_system(&mut self, system: Box<dyn System>) {
        self.systems.push(system);
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    /// The hash of the world state.
    pub fn hash(&self) -> u64 {
        self.world.hash()
    }

    /// Every executed command with its outcome, in execution order. Initial world + this log replays the game.
    pub fn log(&self) -> &[Executed] {
        &self.log
    }

    /// Queues a command. It must be for a later hour than the current one.
    pub fn submit(&mut self, command: Command) -> Result<u64, SubmitError> {
        self.queue.submit(command, self.world.time)
    }

    /// Simulates one hour.
    pub fn step(&mut self) -> StepReport {
        self.world.time = self.world.time.plus_hours(1);
        let now = self.world.time;
        let due = self.queue.take_due(now);
        let commands = due.len();
        let mut rejected = 0;
        for (command, sequence) in due {
            let outcome = apply(&mut self.world, &self.rules, &command.kind);
            if outcome != Outcome::Applied {
                rejected += 1;
            }
            self.log.push(Executed { command, sequence, outcome });
        }
        let pulses = now.pulses();
        self.run_pulse(Pulse::Hourly);
        if pulses.day {
            self.run_pulse(Pulse::Daily);
        }
        if pulses.month {
            self.run_pulse(Pulse::Monthly);
        }
        if pulses.year {
            self.run_pulse(Pulse::Yearly);
        }
        StepReport {
            time: now,
            commands,
            rejected,
            new_day: pulses.day,
            new_month: pulses.month,
            new_year: pulses.year,
        }
    }

    pub fn run_hours(&mut self, hours: u64) {
        for _ in 0..hours {
            self.step();
        }
    }

    pub fn run_days(&mut self, days: u64) {
        self.run_hours(days.saturating_mul(HOURS_PER_DAY as u64));
    }

    /// Runs until the clock reaches `time` (no-op if it already has).
    pub fn run_until(&mut self, time: GameTime) {
        while self.world.time < time {
            self.step();
        }
    }

    fn run_pulse(&mut self, pulse: Pulse) {
        for system in &self.systems {
            if system.pulse() == pulse {
                system.run(&mut self.world, &self.rules);
            }
        }
    }
}

fn apply(world: &mut World, rules: &Rules, kind: &CommandKind) -> Outcome {
    match kind {
        CommandKind::SetStateController { state, controller } => {
            if !world.has_country(*controller) {
                return Outcome::Rejected(Rejection::UnknownCountry(*controller));
            }
            match world.states.get_mut(state) {
                Some(control) => {
                    control.controller = Some(*controller);
                    Outcome::Applied
                }
                None => Outcome::Rejected(Rejection::UnknownState(*state)),
            }
        }
        CommandKind::DeclareWar { attacker, defender } => {
            for tag in [attacker, defender] {
                if !world.has_country(*tag) {
                    return Outcome::Rejected(Rejection::UnknownCountry(*tag));
                }
            }
            if attacker == defender {
                return Outcome::Rejected(Rejection::SameCountry(*attacker));
            }
            if !world.wars.insert(world::war_key(*attacker, *defender)) {
                return Outcome::Rejected(Rejection::AlreadyAtWar(*attacker, *defender));
            }
            Outcome::Applied
        }
        CommandKind::Move { division, target } => {
            let Some(d) = world.divisions.get(division) else {
                return Outcome::Rejected(Rejection::UnknownDivision(*division));
            };
            if d.retreating() {
                return Outcome::Rejected(Rejection::Retreating(*division));
            }
            if *target == d.location {
                if let Some(d) = world.divisions.get_mut(division) {
                    d.movement = None;
                }
                return Outcome::Applied;
            }
            let speed = world.templates.get(d.template.0 as usize).and_then(|t| t.stats.speed);
            if rules.movement.is_none() || speed.is_none_or(|s| s <= common::Fixed::ZERO) {
                return Outcome::Rejected(Rejection::CannotMove(*division));
            }
            let owner = d.owner;
            let path = rules.network.path(d.location, *target, |p| movement::passable_for(world, owner, p));
            let Some(path) = path else {
                return Outcome::Rejected(Rejection::NoPath { division: *division, target: *target });
            };
            if let Some(d) = world.divisions.get_mut(division) {
                d.movement = Some(movement::Movement { path, progress: common::Fixed::ZERO, retreat: false });
            }
            Outcome::Applied
        }
        CommandKind::Research { country, slot, tech } => {
            let Some(r) = rules.research.as_ref() else {
                return Outcome::Rejected(Rejection::NoResearch);
            };
            let now = world.time;
            let Some(c) = world.research.get_mut(country) else {
                return Outcome::Rejected(Rejection::UnknownCountry(*country));
            };
            let Some(current) = c.slots.get(*slot) else {
                return Outcome::Rejected(Rejection::UnknownSlot { country: *country, slot: *slot });
            };
            if let Some(t) = tech {
                // Choosing again the technology already in this slot changes nothing.
                if current.tech.as_deref() == Some(t.as_str()) {
                    return Outcome::Applied;
                }
                if let Err(why) = c.can_start(r, t) {
                    return Outcome::Rejected(Rejection::CannotResearch { tech: t.clone(), why });
                }
            }
            c.assign(r, *slot, tech.as_deref(), now);
            Outcome::Applied
        }
        CommandKind::AddProductionLine { country, equipment, factories } => {
            let Some(p) = rules.production.as_ref() else {
                return Outcome::Rejected(Rejection::NoProduction);
            };
            let known = |t: &str| world.research.get(country).is_some_and(|r| r.known.contains(t));
            if let Err(why) = production::CountryProduction::can_produce(p, &known, equipment) {
                return Outcome::Rejected(Rejection::CannotProduce { equipment: equipment.clone(), why });
            }
            let Some(c) = world.production.get_mut(country) else {
                return Outcome::Rejected(Rejection::UnknownCountry(*country));
            };
            c.lines.push(production::Line::new(p, equipment, *factories));
            Outcome::Applied
        }
        CommandKind::SetLineFactories { country, line, factories } => {
            let Some(p) = rules.production.as_ref() else {
                return Outcome::Rejected(Rejection::NoProduction);
            };
            let Some(c) = world.production.get_mut(country) else {
                return Outcome::Rejected(Rejection::UnknownCountry(*country));
            };
            let Some(l) = c.lines.get_mut(*line) else {
                return Outcome::Rejected(Rejection::UnknownLine { country: *country, line: *line });
            };
            l.set_factories(p, *factories);
            Outcome::Applied
        }
        CommandKind::RemoveProductionLine { country, line } => {
            let Some(c) = world.production.get_mut(country) else {
                return Outcome::Rejected(Rejection::UnknownCountry(*country));
            };
            if *line >= c.lines.len() {
                return Outcome::Rejected(Rejection::UnknownLine { country: *country, line: *line });
            }
            c.lines.remove(*line);
            Outcome::Applied
        }
    }
}
