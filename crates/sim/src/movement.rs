//! Land movement: the province graph divisions move on, the paths they take and how far they get each hour.
//!
//! **Sources and guesses** (`docs/CANON.md`, "Land movement"). The community wiki ("Terrain", "Paths", read
//! 2026-12-07) says that a path between two adjacent provinces is the straight line between their centres, traced on
//! a pixel grid so that diagonal lines are longer, and that the terrain along it, with its length, gives its movement
//! cost; a terrain's `movement_cost` "increases the distance units have to travel by this factor". From that, as a
//! hypothesis until oracle O5 measures movement:
//!
//! - a province's centre is the mean of its pixels, rounded down (guess: the wiki does not say which centre);
//! - the line is traced as 4-connected pixel steps (so its length is `|dx| + |dy|`, which makes diagonals longer as
//!   the wiki says); each step costs the `movement_cost` of the terrain of the province the pixel belongs to;
//! - provinces are neighbours where their pixels touch (not across the map's left-right seam, unmeasured), or where
//!   `map/adjacencies.csv` has a `sea` crossing; `impassable` lines remove a border; provinces of `impassable` states
//!   are not part of the graph. Lines with an empty type attach a rule whose passage depends on triggers (script
//!   layer) and are not crossings yet;
//! - a division covers `speed × factor / MAP_SCALE_PIXEL_TO_KM` of path cost per hour (speed in km/h, cost in
//!   pixels; `NGame.MAP_SCALE_PIXEL_TO_KM` converts). `factor = 1 + modifiers`, at least 0, the modifiers added:
//!   `INFRASTRUCTURE_MOVEMENT_SPEED_IMPACT` per infrastructure level below the maximum in the province entered,
//!   `RETREAT_SPEED_FACTOR` when retreating, and for low organisation `ZERO_ORG_MOVEMENT_MODIFIER` (at 0
//!   organisation; on a move into hostile ground it starts below `LOW_ORG_FOR_ATTACK` of full organisation and grows
//!   linearly to the full value at 0). While attacking a defended province, progress is multiplied by
//!   `COMBAT_MOVEMENT_SPEED` and stops at the end of the path until the defenders are gone;
//! - entering a province of a country at war with the division's owner takes control of it and costs
//!   `ORG_LOSS_FACTOR_ON_CONQUER` of full organisation.
//!
//! Organisation regained at rest and the smaller regain while marching (`HOURLY_ORG_MOVEMENT_IMPACT`) are
//! [`crate::organisation`]'s, measured by oracle O7.
//!
//! Not modelled yet: rivers (`RIVER_CROSSING_SPEED_PENALTY*`), supply, weather, fuel, attrition, strategic
//! redeployment, naval transport, military access and allies, `LAND_SPEED_MODIFIER` ("basic speed control", meaning
//! unknown).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::fmt;

use common::Fixed;
use data::Database;
use data::Tag;
use data::adjacencies::AdjacencyKind;
use data::defines::Defines;
use data::provinces::{ProvinceId, ProvinceKind};
use map::ProvinceMap;

use crate::army::DivisionId;
use crate::hash::{StateHash, StateHasher};
use crate::land_combat::terrain_attack;
use crate::world::World;
use crate::{Pulse, Rules, System};

/// A move order being carried out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Movement {
    /// Provinces still to enter, the next one first.
    pub path: Vec<ProvinceId>,
    /// Path cost covered towards the next province.
    pub progress: Fixed,
    /// A retreat after a lost battle: faster, and the division neither attacks nor defends.
    pub retreat: bool,
}

impl StateHash for Movement {
    fn hash_into(&self, h: &mut StateHasher) {
        self.path.hash_into(h);
        self.progress.hash_into(h);
        self.retreat.hash_into(h);
    }
}

/// A connection to a neighbouring province.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    pub to: ProvinceId,
    /// Path length in pixels, each pixel weighted by its terrain's movement cost.
    pub cost: Fixed,
}

/// What movement and battles need to know about one land province.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Centre in map pixels.
    pub centre: (i64, i64),
    /// The attacker's modifier from the province's terrain (see [`terrain_attack`]).
    pub terrain_attack: Fixed,
    /// Infrastructure levels below the maximum at the start (state level of the building marked
    /// `infrastructure = yes`).
    pub infrastructure_gap: i64,
    /// Neighbours, by province id.
    pub edges: Vec<Edge>,
}

/// The land provinces and how they connect.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Network {
    pub nodes: BTreeMap<ProvinceId, Node>,
    /// The highest infrastructure level a state may have (`state_max` of the building marked
    /// `infrastructure = yes`); 0 when unknown.
    pub infrastructure_max: i64,
}

/// What building the network left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkReport {
    /// Land provinces of impassable states.
    pub impassable_provinces: usize,
    /// Land provinces without a pixel on the map.
    pub without_pixels: usize,
    /// Borders removed by `impassable` adjacencies.
    pub impassable_borders: usize,
    /// `sea` crossings added.
    pub sea_crossings: usize,
    /// Adjacencies with an empty type (rules with triggers), not used.
    pub rule_crossings_skipped: usize,
    /// Provinces whose terrain has no `movement_cost` (counted as 1).
    pub terrain_without_cost: usize,
}

impl Network {
    /// The graph of the land provinces from the province bitmap and the definitions.
    pub fn build(db: &Database, map: &ProvinceMap) -> (Network, NetworkReport) {
        let mut report = NetworkReport::default();

        let impassable_state_provinces: BTreeSet<ProvinceId> =
            db.states.by_id.values().filter(|s| s.impassable).flat_map(|s| s.provinces.iter().copied()).collect();
        // Infrastructure gap by province, from its state's starting level.
        let infrastructure = db.buildings.list.iter().find(|b| b.flag("infrastructure") == Some(true));
        let mut gap: BTreeMap<ProvinceId, i64> = BTreeMap::new();
        let mut infrastructure_max = 0;
        if let Some(infra) = infrastructure {
            let max = i64::from(infra.level_cap.state_max.unwrap_or(0));
            infrastructure_max = max;
            for state in db.states.by_id.values() {
                let level = state
                    .history
                    .buildings
                    .state
                    .iter()
                    .filter(|b| b.building == infra.name && !b.conditional)
                    .map(|b| b.level)
                    .max()
                    .unwrap_or(0);
                for p in &state.provinces {
                    gap.insert(*p, (max - level).max(0));
                }
            }
        }

        // Movement cost of every province id (1 where unknown), as a dense table for the line tracer.
        let max_id = db.provinces.by_id.keys().map(|p| p.0).max().unwrap_or(0) as usize;
        let mut cost = vec![Fixed::ONE; max_id + 1];
        for (id, def) in &db.provinces.by_id {
            match db.terrain.get(&def.terrain).and_then(|t| t.movement_cost) {
                Some(c) => {
                    if let Some(slot) = cost.get_mut(id.0 as usize) {
                        *slot = c;
                    }
                }
                None => report.terrain_without_cost += 1,
            }
        }

        // Centres: the mean pixel of every land province.
        let ids = map.ids();
        let width = ids.width() as usize;
        let mut sums: BTreeMap<u32, (i64, i64, i64)> = BTreeMap::new();
        let mut land = vec![false; max_id + 1];
        for (id, def) in &db.provinces.by_id {
            if def.kind == ProvinceKind::Land {
                if impassable_state_provinces.contains(id) {
                    report.impassable_provinces += 1;
                } else if let Some(slot) = land.get_mut(id.0 as usize) {
                    *slot = true;
                }
            }
        }
        if width > 0 {
            for (i, id) in ids.as_slice().iter().enumerate() {
                if land.get(*id as usize).copied().unwrap_or(false) {
                    let e = sums.entry(*id).or_insert((0, 0, 0));
                    e.0 += (i % width) as i64;
                    e.1 += (i / width) as i64;
                    e.2 += 1;
                }
            }
        }
        let mut network = Network { infrastructure_max, ..Network::default() };
        for (id, def) in &db.provinces.by_id {
            if !land.get(id.0 as usize).copied().unwrap_or(false) {
                continue;
            }
            let Some(&(sx, sy, n)) = sums.get(&id.0) else {
                report.without_pixels += 1;
                continue;
            };
            let terrain = db.terrain.get(&def.terrain).map_or(Fixed::ZERO, terrain_attack);
            network.nodes.insert(
                *id,
                Node {
                    centre: (sx / n, sy / n),
                    terrain_attack: terrain,
                    infrastructure_gap: gap.get(id).copied().unwrap_or(0),
                    edges: Vec::new(),
                },
            );
        }

        // Pairs of neighbours, smaller id first.
        let mut pairs: BTreeSet<(ProvinceId, ProvinceId)> = BTreeSet::new();
        for b in map.borders() {
            if network.nodes.contains_key(&b.a) && network.nodes.contains_key(&b.b) {
                pairs.insert((b.a.min(b.b), b.a.max(b.b)));
            }
        }
        for adj in &db.adjacencies.list {
            let pair = (adj.from.min(adj.to), adj.from.max(adj.to));
            match adj.kind {
                AdjacencyKind::Impassable => {
                    if pairs.remove(&pair) {
                        report.impassable_borders += 1;
                    }
                }
                AdjacencyKind::Sea => {
                    if network.nodes.contains_key(&pair.0) && network.nodes.contains_key(&pair.1) && pairs.insert(pair)
                    {
                        report.sea_crossings += 1;
                    }
                }
                AdjacencyKind::Unspecified => report.rule_crossings_skipped += 1,
            }
        }

        let pixel_cost = |x: i64, y: i64| -> Fixed {
            if x < 0 || y < 0 {
                return Fixed::ONE;
            }
            ids.get(x as u32, y as u32).and_then(|id| cost.get(*id as usize)).copied().unwrap_or(Fixed::ONE)
        };
        for (a, b) in pairs {
            let (Some(na), Some(nb)) = (network.nodes.get(&a), network.nodes.get(&b)) else { continue };
            let c = trace_cost(na.centre, nb.centre, pixel_cost);
            if let Some(n) = network.nodes.get_mut(&a) {
                n.edges.push(Edge { to: b, cost: c });
            }
            if let Some(n) = network.nodes.get_mut(&b) {
                n.edges.push(Edge { to: a, cost: c });
            }
        }
        for node in network.nodes.values_mut() {
            node.edges.sort_by_key(|e| e.to);
        }
        (network, report)
    }

    /// The edge from `from` to `to`, if they are neighbours.
    pub fn edge(&self, from: ProvinceId, to: ProvinceId) -> Option<Edge> {
        let edges = &self.nodes.get(&from)?.edges;
        edges.binary_search_by_key(&to, |e| e.to).ok().and_then(|i| edges.get(i)).copied()
    }

    /// The cheapest path from `from` to `to` through provinces for which `passable` holds (`to` included, `from`
    /// not checked), as the provinces to enter in order. Ties go to the lower province id. `None` if there is none or
    /// `from == to`.
    pub fn path(
        &self,
        from: ProvinceId,
        to: ProvinceId,
        passable: impl Fn(ProvinceId) -> bool,
    ) -> Option<Vec<ProvinceId>> {
        if from == to || !self.nodes.contains_key(&from) || !self.nodes.contains_key(&to) || !passable(to) {
            return None;
        }
        let mut best: BTreeMap<ProvinceId, (Fixed, ProvinceId)> = BTreeMap::new();
        let mut done: BTreeSet<ProvinceId> = BTreeSet::new();
        let mut queue = BinaryHeap::new();
        queue.push(Reverse((Fixed::ZERO, from)));
        while let Some(Reverse((dist, at))) = queue.pop() {
            if !done.insert(at) {
                continue;
            }
            if at == to {
                break;
            }
            let Some(node) = self.nodes.get(&at) else { continue };
            for e in &node.edges {
                if done.contains(&e.to) || !passable(e.to) {
                    continue;
                }
                let d = dist + e.cost;
                let better = match best.get(&e.to) {
                    None => true,
                    Some(&(old, via)) => d < old || (d == old && at < via),
                };
                if better {
                    best.insert(e.to, (d, at));
                    queue.push(Reverse((d, e.to)));
                }
            }
        }
        if !done.contains(&to) {
            return None;
        }
        let mut path = vec![to];
        let mut at = to;
        while let Some(&(_, via)) = best.get(&at) {
            if via == from {
                path.reverse();
                return Some(path);
            }
            path.push(via);
            at = via;
        }
        None
    }
}

/// Cost of the 4-connected pixel line from `a` to `b`: every pixel stepped onto adds `pixel_cost` of it, so a line of
/// plain pixels costs `|dx| + |dy|`. At a tie the vertical step goes first.
pub fn trace_cost(a: (i64, i64), b: (i64, i64), pixel_cost: impl Fn(i64, i64) -> Fixed) -> Fixed {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (ax, ay) = (dx.abs(), dy.abs());
    let (sx, sy) = (dx.signum(), dy.signum());
    let (mut x, mut y) = a;
    let (mut ix, mut iy) = (0i64, 0i64);
    let mut total = Fixed::ZERO;
    while ix < ax || iy < ay {
        // Step along x while the line's next x crossing comes before its next y crossing.
        if iy >= ay || (ix < ax && (1 + 2 * ix) * ay < (1 + 2 * iy) * ax) {
            x += sx;
            ix += 1;
        } else {
            y += sy;
            iy += 1;
        }
        total += pixel_cost(x, y);
    }
    total
}

/// Movement constants from the defines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovementRules {
    pub km_per_pixel: Fixed,
    pub infrastructure_impact: Fixed,
    pub combat_speed: Fixed,
    pub retreat_bonus: Fixed,
    pub zero_org_modifier: Fixed,
    pub low_org_for_attack: Fixed,
    pub org_loss_on_conquer: Fixed,
}

/// A define the movement rules need is missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingDefine(pub String);

impl fmt::Display for MissingDefine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "missing or malformed define `{}`", self.0)
    }
}

impl std::error::Error for MissingDefine {}

impl MovementRules {
    pub fn from_defines(defines: &Defines) -> Result<MovementRules, MissingDefine> {
        let number = |path: &str| defines.number(path).ok_or_else(|| MissingDefine(path.to_string()));
        let km_per_pixel = number("NDefines.NGame.MAP_SCALE_PIXEL_TO_KM")?;
        if km_per_pixel <= Fixed::ZERO {
            return Err(MissingDefine("NDefines.NGame.MAP_SCALE_PIXEL_TO_KM".to_string()));
        }
        Ok(MovementRules {
            km_per_pixel,
            infrastructure_impact: number("NDefines.NMilitary.INFRASTRUCTURE_MOVEMENT_SPEED_IMPACT")?,
            combat_speed: number("NDefines.NMilitary.COMBAT_MOVEMENT_SPEED")?,
            retreat_bonus: number("NDefines.NMilitary.RETREAT_SPEED_FACTOR")?,
            zero_org_modifier: number("NDefines.NMilitary.ZERO_ORG_MOVEMENT_MODIFIER")?,
            low_org_for_attack: number("NDefines.NMilitary.LOW_ORG_FOR_ATTACK")?,
            org_loss_on_conquer: number("NDefines.NMilitary.ORG_LOSS_FACTOR_ON_CONQUER")?,
        })
    }
}

/// Whether a division of `owner` may move through a province controlled by `controller`: its own, or an enemy's.
pub fn passable_for(world: &World, owner: Tag, province: ProvinceId) -> bool {
    match world.province_control.get(&province) {
        Some(&controller) => controller == owner || world.at_war(owner, controller),
        None => false,
    }
}

/// Whether `province` holds a division of a country at war with `owner` that is not retreating.
pub fn hostile_present(world: &World, owner: Tag, province: ProvinceId) -> bool {
    world.divisions.values().any(|d| d.location == province && !d.retreating() && world.at_war(owner, d.owner))
}

/// Path cost a division covers in one hour on its way into `next`, before any combat factor.
fn hourly_progress(world: &World, rules: &Rules, mv: &MovementRules, id: DivisionId, next: ProvinceId) -> Fixed {
    let Some(d) = world.divisions.get(&id) else { return Fixed::ZERO };
    let Some(stats) = world.templates.get(d.template.0 as usize).map(|t| &t.stats) else { return Fixed::ZERO };
    let Some(speed) = stats.speed else { return Fixed::ZERO };
    let gap = rules.network.nodes.get(&next).map_or(0, |n| n.infrastructure_gap);
    let mut modifier = mv.infrastructure_impact * Fixed::from_int(gap);
    let retreat = d.retreating();
    if retreat {
        modifier += mv.retreat_bonus;
    }
    let share = d.organisation.checked_div(stats.organisation).unwrap_or(Fixed::ZERO).clamp(Fixed::ZERO, Fixed::ONE);
    let hostile = world.province_control.get(&next).is_some_and(|c| world.at_war(d.owner, *c))
        || hostile_present(world, d.owner, next);
    if hostile && !retreat && share < mv.low_org_for_attack {
        // 1 at no organisation, 0 at `LOW_ORG_FOR_ATTACK` of full organisation.
        let depth = Fixed::ONE - share.checked_div(mv.low_org_for_attack).unwrap_or(Fixed::ONE);
        modifier += mv.zero_org_modifier * depth;
    } else if share <= Fixed::ZERO {
        modifier += mv.zero_org_modifier;
    }
    let factor = (Fixed::ONE + modifier).max(Fixed::ZERO);
    (speed * factor).checked_div(mv.km_per_pixel).unwrap_or(Fixed::ZERO)
}

/// Moves every division with an order, in id order, by one hour. Hourly.
#[derive(Debug, Default)]
pub struct Marching;

impl System for Marching {
    fn name(&self) -> &str {
        "land movement"
    }

    fn pulse(&self) -> Pulse {
        Pulse::Hourly
    }

    fn run(&self, world: &mut World, rules: &Rules) {
        let Some(mv) = rules.movement.as_ref() else { return };
        let moving: Vec<DivisionId> =
            world.divisions.iter().filter(|(_, d)| d.movement.is_some()).map(|(id, _)| *id).collect();
        for id in moving {
            let Some(d) = world.divisions.get(&id) else { continue };
            let (owner, from) = (d.owner, d.location);
            let Some(next) = d.next_province() else {
                if let Some(d) = world.divisions.get_mut(&id) {
                    d.movement = None;
                }
                continue;
            };
            let retreat = d.retreating();
            let edge = rules.network.edge(from, next);
            let allowed = retreat || passable_for(world, owner, next);
            let Some(edge) = edge.filter(|_| allowed) else {
                // The way is gone (no such border, or the province became neutral ground): the order ends.
                if let Some(d) = world.divisions.get_mut(&id) {
                    d.movement = None;
                }
                continue;
            };
            let rate = hourly_progress(world, rules, mv, id, next);
            if !retreat && hostile_present(world, owner, next) {
                // An attack: join (or open) the battle there and creep forward, never arriving while defended.
                let battle = world.battles.entry(next).or_default();
                if !battle.attackers.contains(&id) {
                    battle.attackers.push(id);
                }
                if let Some(m) = world.divisions.get_mut(&id).and_then(|d| d.movement.as_mut()) {
                    m.progress = (m.progress + rate * mv.combat_speed).min(edge.cost);
                }
                continue;
            }
            let Some(d) = world.divisions.get_mut(&id) else { continue };
            let Some(m) = d.movement.as_mut() else { continue };
            m.progress += rate;
            if m.progress < edge.cost {
                continue;
            }
            // Arrival. Guess: progress beyond the province is not carried over.
            m.path.remove(0);
            m.progress = Fixed::ZERO;
            if m.path.is_empty() {
                d.movement = None;
            }
            d.location = next;
            let controller = world.province_control.get(&next).copied();
            if let Some(c) = controller
                && c != owner
                && world.at_war(owner, c)
            {
                world.province_control.insert(next, owner);
                if let Some(d) = world.divisions.get_mut(&id) {
                    let full = world.templates.get(d.template.0 as usize).map_or(Fixed::ZERO, |t| t.stats.organisation);
                    d.organisation = (d.organisation - full * mv.org_loss_on_conquer).max(Fixed::ZERO);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_and_diagonal_lines() {
        let one = |_: i64, _: i64| Fixed::ONE;
        assert_eq!(trace_cost((0, 0), (10, 0), one), Fixed::from_int(10));
        assert_eq!(trace_cost((5, 5), (5, -3), one), Fixed::from_int(8));
        // A diagonal is as long as its two legs.
        assert_eq!(trace_cost((0, 0), (6, 6), one), Fixed::from_int(12));
        assert_eq!(trace_cost((3, 3), (3, 3), one), Fixed::ZERO);
        // Terrain weighs each pixel stepped onto: x >= 5 costs 2.
        let cost = |x: i64, _: i64| if x >= 5 { Fixed::from_int(2) } else { Fixed::ONE };
        assert_eq!(trace_cost((0, 0), (10, 0), cost), Fixed::from_int(4 + 12));
    }

    #[test]
    fn line_visits_each_pixel_once_and_ends_at_the_target() {
        for b in [(7, 3), (-4, 9), (2, -11), (-6, -6), (0, 5)] {
            let visited = std::cell::RefCell::new(Vec::new());
            trace_cost((0, 0), b, |x, y| {
                visited.borrow_mut().push((x, y));
                Fixed::ONE
            });
            let v = visited.into_inner();
            assert_eq!(v.last().copied(), Some(b));
            assert_eq!(v.len() as i64, b.0.abs() + b.1.abs());
            let unique: BTreeSet<_> = v.iter().collect();
            assert_eq!(unique.len(), v.len());
        }
    }

    fn line_network() -> Network {
        // 1 - 2 - 3 and a costly detour 1 - 4 - 3.
        let node = |edges: &[(u32, i64)]| Node {
            centre: (0, 0),
            terrain_attack: Fixed::ZERO,
            infrastructure_gap: 0,
            edges: edges.iter().map(|&(to, c)| Edge { to: ProvinceId(to), cost: Fixed::from_int(c) }).collect(),
        };
        let mut n = Network::default();
        n.nodes.insert(ProvinceId(1), node(&[(2, 10), (4, 3)]));
        n.nodes.insert(ProvinceId(2), node(&[(1, 10), (3, 10)]));
        n.nodes.insert(ProvinceId(3), node(&[(2, 10), (4, 30)]));
        n.nodes.insert(ProvinceId(4), node(&[(1, 3), (3, 30)]));
        n
    }

    #[test]
    fn cheapest_path_and_passability() {
        let n = line_network();
        let p = |v: &[u32]| v.iter().map(|&i| ProvinceId(i)).collect::<Vec<_>>();
        assert_eq!(n.path(ProvinceId(1), ProvinceId(3), |_| true), Some(p(&[2, 3])));
        assert_eq!(n.path(ProvinceId(1), ProvinceId(3), |q| q != ProvinceId(2)), Some(p(&[4, 3])));
        assert_eq!(n.path(ProvinceId(1), ProvinceId(3), |q| q == ProvinceId(3)), None);
        assert_eq!(n.path(ProvinceId(1), ProvinceId(1), |_| true), None);
        assert_eq!(n.path(ProvinceId(1), ProvinceId(9), |_| true), None);
        assert_eq!(n.edge(ProvinceId(4), ProvinceId(1)).map(|e| e.cost), Some(Fixed::from_int(3)));
        assert_eq!(n.edge(ProvinceId(4), ProvinceId(2)), None);
    }
}
