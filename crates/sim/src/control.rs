//! Occupation: who controls a state once its provinces change hands (milestone M8).
//!
//! **Measured by oracle O9** (`docs/CANON.md`, "Occupation"; the `setcontroller` console command in a 1936 game,
//! read from plain-text saves): a state is controlled by the country that controls **more than half of its victory
//! points**, else by its owner. Half is not enough (3 of 6 points, either way round), the biggest victory point alone
//! is not enough, a majority of provinces with few points is not enough, and control goes back to the owner as soon as
//! the occupier holds half or less. The owner of a state another country controls cannot use its military factories
//! ([`crate::production::available_factories`] already asks for owner and controller to be the same).
//!
//! **Guesses:** a state without victory points goes by more than half of its provinces; victory points are those of
//! the undated state history; with three or more controllers the owner keeps a state no one holds more than half of.

use std::collections::BTreeMap;

use common::Fixed;
use data::provinces::ProvinceId;
use data::states::StateId;
use data::{Database, Tag};

use crate::world::World;

/// The provinces and victory points of each state: what deciding a state's controller needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Territory {
    /// The state of each province; a province listed by several states belongs to the first by id.
    pub state_of: BTreeMap<ProvinceId, StateId>,
    /// Provinces of each state, in the order of its definition (without those kept by an earlier state).
    pub provinces: BTreeMap<StateId, Vec<ProvinceId>>,
    /// Victory points of each province that has some.
    pub victory_points: BTreeMap<ProvinceId, Fixed>,
}

impl Territory {
    pub fn from_database(db: &Database) -> Territory {
        let mut out = Territory::default();
        for (id, def) in &db.states.by_id {
            for p in &def.provinces {
                if !out.state_of.contains_key(p) {
                    out.state_of.insert(*p, *id);
                    out.provinces.entry(*id).or_default().push(*p);
                }
            }
            for (p, points) in &def.history.victory_points {
                if out.state_of.get(p) == Some(id) && *points > Fixed::ZERO {
                    *out.victory_points.entry(*p).or_insert(Fixed::ZERO) += *points;
                }
            }
        }
        out
    }

    /// The controller of `state` by the rule above, from the province controllers of `world`; `None` for a state
    /// this territory does not know.
    pub fn controller(&self, world: &World, state: StateId) -> Option<Tag> {
        let provinces = self.provinces.get(&state)?;
        let owner = world.states.get(&state).and_then(|s| s.owner);
        let total = provinces.iter().filter_map(|p| self.victory_points.get(p)).fold(Fixed::ZERO, |a, v| a + *v);
        let by_points = total > Fixed::ZERO;
        let mut held: BTreeMap<Tag, Fixed> = BTreeMap::new();
        for p in provinces {
            let Some(c) = world.province_control.get(p).copied().or(owner) else { continue };
            let weight =
                if by_points { self.victory_points.get(p).copied().unwrap_or(Fixed::ZERO) } else { Fixed::ONE };
            *held.entry(c).or_insert(Fixed::ZERO) += weight;
        }
        let whole = if by_points { total } else { Fixed::from_int(provinces.len() as i64) };
        let majority = held.into_iter().find(|(_, w)| *w * Fixed::from_int(2) > whole).map(|(t, _)| t);
        majority.or(owner)
    }

    /// After `province` changed hands: sets its state's controller.
    pub fn update(&self, world: &mut World, province: ProvinceId) {
        let Some(state) = self.state_of.get(&province).copied() else { return };
        let controller = self.controller(world, state);
        if let Some(s) = world.states.get_mut(&state) {
            s.controller = controller;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::GameTime;
    use crate::world::StateControl;

    fn tag(s: &str) -> Tag {
        Tag::parse(s).unwrap_or_else(|| panic!("{s}"))
    }

    /// Oracle O9's state 835 (Haraghe): six provinces with 2, 3 and 1 victory points.
    fn haraghe() -> (Territory, World) {
        let mut t = Territory::default();
        let ps: Vec<ProvinceId> = [7980, 12714, 12757, 12812, 13249, 13253].into_iter().map(ProvinceId).collect();
        for p in &ps {
            t.state_of.insert(*p, StateId(835));
        }
        t.provinces.insert(StateId(835), ps.clone());
        t.victory_points.insert(ProvinceId(7980), Fixed::from_int(2));
        t.victory_points.insert(ProvinceId(13249), Fixed::from_int(3));
        t.victory_points.insert(ProvinceId(12812), Fixed::ONE);
        let mut w = World::empty(GameTime(0), 1);
        w.states.insert(StateId(835), StateControl { owner: Some(tag("ETH")), controller: Some(tag("ETH")) });
        for p in ps {
            w.province_control.insert(p, tag("ETH"));
        }
        (t, w)
    }

    fn occupy(t: &Territory, w: &mut World, ita: &[u32], eth: &[u32]) -> Option<Tag> {
        for p in ita {
            w.province_control.insert(ProvinceId(*p), tag("ITA"));
            t.update(w, ProvinceId(*p));
        }
        for p in eth {
            w.province_control.insert(ProvinceId(*p), tag("ETH"));
            t.update(w, ProvinceId(*p));
        }
        w.states[&StateId(835)].controller
    }

    #[test]
    fn oracle_o9_more_than_half_of_the_victory_points() {
        let (t, mut w) = haraghe();
        let (ita, eth) = (Some(tag("ITA")), Some(tag("ETH")));
        // 3 of 6 points without the biggest one: no.
        assert_eq!(occupy(&t, &mut w, &[7980, 12812], &[]), eth);
        // 3 of 6 points, the biggest one: no.
        assert_eq!(occupy(&t, &mut w, &[13249], &[7980, 12812]), eth);
        // 4 of 6 provinces, 1 point: no.
        assert_eq!(occupy(&t, &mut w, &[12714, 12757, 13253, 12812], &[13249]), eth);
        // 2 of 6 provinces, 4 points: yes.
        assert_eq!(occupy(&t, &mut w, &[13249], &[12714, 12757, 13253]), ita);
        // Back to 3 of 6: the owner again at once.
        assert_eq!(occupy(&t, &mut w, &[], &[12812]), eth);
    }

    #[test]
    fn a_state_without_victory_points_goes_by_its_provinces() {
        let (mut t, mut w) = haraghe();
        t.victory_points.clear();
        assert_eq!(occupy(&t, &mut w, &[7980, 12714, 12757], &[]), Some(tag("ETH")), "half");
        assert_eq!(occupy(&t, &mut w, &[12812], &[]), Some(tag("ITA")), "four of six");
    }
}
