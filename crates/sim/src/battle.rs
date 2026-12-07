//! Battles in the world: the existing one-on-one combat ([`crate::land_combat`]) fought hour by hour in the
//! provinces that divisions attack.
//!
//! A battle opens when a division moves towards a province that holds divisions of a country at war with its owner
//! ([`crate::movement::Marching`]); it is keyed by that province. Each hour [`LandCombat`]:
//!
//! 1. refreshes who takes part: attackers are the divisions still moving into the province (not retreating),
//!    defenders every division in the province at war with an attacker (not retreating);
//! 2. if no pair is fighting, pairs the first attacker and the first defender (in joining and id order) that can
//!    still fight; a defender that cannot fight retreats, an attacker that cannot fight gives up its order;
//! 3. fights one hour of that pair with [`Fighting::hour`], the hour's night taken from the clock;
//! 4. when one side stops: a beaten defender retreats to a neighbouring province of its own country with no enemy in
//!    it (the cheapest edge, then the lowest id); with none, it is destroyed; a beaten attacker gives up its order.
//!
//! The battle closes once one side has nobody left; attackers then complete their move. **Guesses** (`docs/CANON.md`,
//! "Battles in the world"): one pair fights at a time, a placeholder until several divisions, targeting, width and
//! reserves get their own oracle scenario (M4 step 4; the wiki's "Targeting" rules are a hypothesis); the retreat
//! choice and the destruction of a division with nowhere to go. The slice fights with [`Guesses::best_fit`]
//! (fitted to oracles O2–O2j), without combat tactics (which a side may pick depends on triggers, M5), with the
//! terrain of the province and without rivers (not read yet).

use common::Fixed;

use crate::army::DivisionId;
use crate::hash::{StateHash, StateHasher};
use crate::land_combat::{Engagement, Fighter, Fighting, Setup, TacticChoice, Winner};
use crate::movement::Movement;
use crate::world::World;
use crate::{Pulse, Rules, System};
use data::provinces::ProvinceId;

/// One battle, in the province defended.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Battle {
    /// In joining order.
    pub attackers: Vec<DivisionId>,
    /// In id order, as of the last hour.
    pub defenders: Vec<DivisionId>,
    /// The pair fighting now.
    pub front: Option<Front>,
    /// Hours fought so far.
    pub hours: u32,
}

/// Two divisions fighting each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Front {
    pub attacker: DivisionId,
    pub defender: DivisionId,
    /// Their battle state; strength, organisation and equipment are refreshed from the divisions every hour, so a
    /// division fighting in two places loses in both.
    pub attacker_state: Fighter,
    pub defender_state: Fighter,
    pub engagement: Engagement,
}

/// Fights every battle for one hour, in province order. Hourly.
#[derive(Debug, Default)]
pub struct LandCombat;

impl System for LandCombat {
    fn name(&self) -> &str {
        "land combat"
    }

    fn pulse(&self) -> Pulse {
        Pulse::Hourly
    }

    fn run(&self, world: &mut World, rules: &Rules) {
        let Some(combat) = rules.combat.as_ref() else { return };
        let guesses = &rules.guesses;
        let provinces: Vec<ProvinceId> = world.battles.keys().copied().collect();
        for province in provinces {
            let Some(mut battle) = world.battles.remove(&province) else { continue };

            battle.attackers.retain(|id| {
                world.divisions.get(id).is_some_and(|d| !d.retreating() && d.next_province() == Some(province))
            });
            let attacker_owners: Vec<_> =
                battle.attackers.iter().filter_map(|id| world.divisions.get(id).map(|d| d.owner)).collect();
            battle.defenders = world
                .divisions
                .iter()
                .filter(|(_, d)| {
                    d.location == province
                        && !d.retreating()
                        && attacker_owners.iter().any(|&owner| world.at_war(owner, d.owner))
                })
                .map(|(id, _)| *id)
                .collect();
            if let Some(front) = battle.front
                && (!battle.attackers.contains(&front.attacker) || !battle.defenders.contains(&front.defender))
            {
                end_engagement(world, rules, &front);
                battle.front = None;
            }

            if battle.front.is_none() {
                let can_fight = |world: &World, id: &DivisionId| {
                    world.divisions.get(id).is_some_and(|d| {
                        !Fighter::entering(d.strength, d.organisation, d.equipment, d.experience).stopped(guesses)
                    })
                };
                let (fit, beaten): (Vec<DivisionId>, Vec<DivisionId>) =
                    battle.defenders.iter().partition(|id| can_fight(world, id));
                for id in beaten {
                    retreat(world, rules, id, province);
                }
                battle.defenders = fit;
                let (fit, beaten): (Vec<DivisionId>, Vec<DivisionId>) =
                    battle.attackers.iter().partition(|id| can_fight(world, id));
                for id in beaten {
                    if let Some(d) = world.divisions.get_mut(&id) {
                        d.movement = None;
                    }
                }
                battle.attackers = fit;
                let (Some(&a), Some(&d)) = (battle.attackers.first(), battle.defenders.first()) else {
                    // One side has nobody left: the battle is over.
                    continue;
                };
                let entering = |id: DivisionId| {
                    world
                        .divisions
                        .get(&id)
                        .map(|d| Fighter::entering(d.strength, d.organisation, d.equipment, d.experience))
                };
                let (Some(attacker_state), Some(defender_state)) = (entering(a), entering(d)) else { continue };
                battle.front = Some(Front {
                    attacker: a,
                    defender: d,
                    attacker_state,
                    defender_state,
                    engagement: Engagement::default(),
                });
            }
            let Some(mut front) = battle.front else { continue };

            let (Some(att), Some(def)) = (world.divisions.get(&front.attacker), world.divisions.get(&front.defender))
            else {
                continue;
            };
            let (Some(att_stats), Some(def_stats)) = (
                world.templates.get(att.template.0 as usize).map(|t| &t.stats),
                world.templates.get(def.template.0 as usize).map(|t| &t.stats),
            ) else {
                continue;
            };
            for (state, d) in [(&mut front.attacker_state, att), (&mut front.defender_state, def)] {
                state.strength = d.strength;
                state.organisation = d.organisation;
                state.equipment = d.equipment;
            }
            let setup = Setup {
                terrain: rules.network.nodes.get(&province).map_or(Fixed::ZERO, |n| n.terrain_attack),
                ..Setup::default()
            };
            let night = guesses.night.get(usize::from(world.time.hour()).saturating_sub(1)).copied().unwrap_or(false);
            let fighting = Fighting { setup: &setup, night, rules: combat, guesses };
            let (att_stats, def_stats) = (att_stats.clone(), def_stats.clone());
            let winner = fighting.hour(
                (&att_stats, &mut front.attacker_state),
                (&def_stats, &mut front.defender_state),
                &mut front.engagement,
                &mut world.rng,
            );
            battle.hours = battle.hours.saturating_add(1);
            for (id, state) in [(front.attacker, front.attacker_state), (front.defender, front.defender_state)] {
                if let Some(d) = world.divisions.get_mut(&id) {
                    d.strength = state.strength;
                    d.organisation = state.organisation;
                    d.equipment = state.equipment;
                }
            }
            match winner {
                None => battle.front = Some(front),
                Some(w) => {
                    end_engagement(world, rules, &front);
                    battle.front = None;
                    match w {
                        Winner::Attacker => retreat(world, rules, front.defender, province),
                        Winner::Defender | Winner::None => {
                            if let Some(d) = world.divisions.get_mut(&front.attacker) {
                                d.movement = None;
                            }
                        }
                    }
                }
            }
            world.battles.insert(province, battle);
        }
    }
}

/// Keeps the experience the pair gained.
fn end_engagement(world: &mut World, rules: &Rules, front: &Front) {
    let Some(combat) = rules.combat.as_ref() else { return };
    for (id, state) in [(front.attacker, front.attacker_state), (front.defender, front.defender_state)] {
        if let Some(d) = world.divisions.get_mut(&id) {
            d.experience = state.experience(combat, &rules.guesses).max(d.experience);
        }
    }
}

/// Sends a beaten division back to a neighbouring province of its own country without enemies, or destroys it if
/// there is none. **Guess**, see the module documentation.
fn retreat(world: &mut World, rules: &Rules, id: DivisionId, from: ProvinceId) {
    let Some(owner) = world.divisions.get(&id).map(|d| d.owner) else { return };
    let target = rules.network.nodes.get(&from).and_then(|node| {
        node.edges
            .iter()
            .filter(|e| {
                world.province_control.get(&e.to) == Some(&owner)
                    && !crate::movement::hostile_present(world, owner, e.to)
            })
            .min_by_key(|e| (e.cost, e.to))
            .map(|e| e.to)
    });
    match target {
        Some(to) => {
            if let Some(d) = world.divisions.get_mut(&id) {
                d.movement = Some(Movement { path: vec![to], progress: Fixed::ZERO, retreat: true });
            }
        }
        None => {
            world.divisions.remove(&id);
        }
    }
}

impl StateHash for TacticChoice {
    fn hash_into(&self, h: &mut StateHasher) {
        self.weight.hash_into(h);
        self.attacker.hash_into(h);
        self.defender.hash_into(h);
    }
}

impl StateHash for Engagement {
    fn hash_into(&self, h: &mut StateHasher) {
        self.hours.hash_into(h);
        self.attacker_tactic.hash_into(h);
        self.defender_tactic.hash_into(h);
    }
}

impl StateHash for Fighter {
    fn hash_into(&self, h: &mut StateHasher) {
        for v in [
            self.strength,
            self.equipment,
            self.start_equipment,
            self.organisation,
            self.experience_hours,
            self.start_experience,
        ] {
            v.hash_into(h);
        }
    }
}

impl StateHash for Front {
    fn hash_into(&self, h: &mut StateHasher) {
        self.attacker.hash_into(h);
        self.defender.hash_into(h);
        self.attacker_state.hash_into(h);
        self.defender_state.hash_into(h);
        self.engagement.hash_into(h);
    }
}

impl StateHash for Battle {
    fn hash_into(&self, h: &mut StateHasher) {
        self.attackers.hash_into(h);
        self.defenders.hash_into(h);
        self.front.hash_into(h);
        self.hours.hash_into(h);
    }
}
