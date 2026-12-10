//! Land movement: the province graph divisions move on, the paths they take and how far they get each hour.
//!
//! **Sources and guesses** (`docs/CANON.md`, "Land movement"). The community wiki ("Terrain", "Paths", read
//! 2026-12-07) says that a path between two adjacent provinces is the straight line between their centres, traced on
//! a pixel grid, and that the terrain along it, with its length, gives its movement cost; a terrain's
//! `movement_cost` "increases the distance units have to travel by this factor". **Oracle O5** (2026-12-10, hourly
//! plain-text saves of a 1936 game, `oracle/README.md`) read how far divisions got each hour and how long the edges
//! they crossed were, and gave:
//!
//! - the length of an edge is the sum over the 8-connected pixel line between the two centres, both ends included,
//!   of each pixel's `movement_cost / 3` ([`trace_cost`]); with each pixel's terrain read from `terrain.bmp` 7 of 10
//!   measured edges match to the last digit (5 with the terrain of the province the pixel belongs to); the other
//!   three are off by 1 to 3 pixels of other terrain for a reason not found (rivers? the game's rasterisation?);
//! - a division covers `speed / 4` of that length per hour (speed in km/h): 4 km/h infantry 1.0, 5 km/h cavalry 1.25;
//!   `MAP_SCALE_PIXEL_TO_KM` plays no part we could see;
//! - entering provinces 1 to 3 infrastructure levels below the maximum did not slow infantry, so
//!   `INFRASTRUCTURE_MOVEMENT_SPEED_IMPACT` is not applied (its use is unknown);
//! - one infantry division of the same template moved at 0.75 an hour for a reason not found (weather or supply?).
//!
//! Still guesses:
//!
//! - a province's centre is the mean of its pixels, rounded down (it equalled the game's unit positions,
//!   `map/unitstacks.txt`, for all 20 provinces of O5);
//! - provinces are neighbours where their pixels touch (not across the map's left-right seam, unmeasured), or where
//!   `map/adjacencies.csv` has a `sea` crossing; `impassable` lines remove a border; provinces of `impassable` states
//!   are not part of the graph. Lines with an empty type attach a rule whose passage depends on triggers (script
//!   layer) and are not crossings yet;
//! - `factor = 1 + modifiers` multiplies the hourly progress, at least 0, the modifiers added:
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
use map::{IndexedLayer, ProvinceMap};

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
    /// Whether the path costs read each pixel's terrain from `terrain.bmp` (else the province's terrain).
    pub terrain_bitmap: bool,
}

impl Network {
    /// The graph of the land provinces from the province bitmap and the definitions. With `terrain` (`terrain.bmp`,
    /// the size of the province map) a path pixel costs the `movement_cost` of its own terrain (palette index →
    /// graphical terrain → category, oracle O5: 7 of 10 measured edges exact against 5 with the province's terrain);
    /// a pixel whose index or category is unknown, or no bitmap, falls back to the province's terrain.
    pub fn build(db: &Database, map: &ProvinceMap, terrain: Option<&IndexedLayer>) -> (Network, NetworkReport) {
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

        // Movement cost by `terrain.bmp` palette index, `None` where the index has no category with a cost.
        let terrain = terrain.filter(|t| t.indices.width() == ids.width() && t.indices.height() == ids.height());
        report.terrain_bitmap = terrain.is_some();
        let index_cost: Vec<Option<Fixed>> = (0..=255u8)
            .map(|i| {
                db.terrain
                    .graphical_for_index(i)
                    .and_then(|g| db.terrain.get(&g.category))
                    .and_then(|c| c.movement_cost)
            })
            .collect();
        let pixel_cost = |x: i64, y: i64| -> Fixed {
            if x < 0 || y < 0 {
                return Fixed::ONE;
            }
            let (x, y) = (x as u32, y as u32);
            let own = terrain
                .and_then(|t| t.indices.get(x, y))
                .and_then(|i| index_cost.get(usize::from(*i)).copied().flatten());
            own.or_else(|| ids.get(x, y).and_then(|id| cost.get(*id as usize)).copied()).unwrap_or(Fixed::ONE)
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

/// Oracle O5: a pixel of a path costs its terrain's `movement_cost` divided by this (the edge lengths the game's saves
/// imply are sums of `movement_cost / 3` over the line's pixels).
pub const PIXEL_COST_DIVISOR: i64 = 3;

/// Oracle O5: path cost a division covers per hour per km/h of speed (4 km/h infantry: 1 an hour; 5 km/h cavalry:
/// 1.25), as a fraction `1 / SPEED_DIVISOR`.
pub const SPEED_DIVISOR: i64 = 4;

/// Cost of the 8-connected pixel line from `a` to `b`, both ends included: `n = max(|dx|, |dy|)` and pixel `i` of
/// `0..=n` at `a + (2·d·i + n·sign(d)) / (2n)` on each axis (division rounding toward zero; how the game rounds is
/// unmeasured), every pixel adding
/// `pixel_cost` of it divided by [`PIXEL_COST_DIVISOR`]. Oracle O5: with `terrain.bmp` terrain 7 of 10 edges measured
/// to the last digit, the others within 1 to 3 pixels of other terrain.
pub fn trace_cost(a: (i64, i64), b: (i64, i64), pixel_cost: impl Fn(i64, i64) -> Fixed) -> Fixed {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx.abs().max(dy.abs());
    let mut total = Fixed::ZERO;
    for i in 0..=n {
        let at = |d: i64| (2 * d * i + n * d.signum()).checked_div(2 * n).unwrap_or(0);
        total += pixel_cost(a.0 + at(dx), a.1 + at(dy));
    }
    total.checked_div(Fixed::from_int(PIXEL_COST_DIVISOR)).unwrap_or(Fixed::ZERO)
}

/// Movement constants from the defines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovementRules {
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
        Ok(MovementRules {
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
fn hourly_progress(world: &World, mv: &MovementRules, id: DivisionId, next: ProvinceId) -> Fixed {
    let Some(d) = world.divisions.get(&id) else { return Fixed::ZERO };
    let Some(stats) = world.templates.get(d.template.0 as usize).map(|t| &t.stats) else { return Fixed::ZERO };
    let Some(speed) = stats.speed else { return Fixed::ZERO };
    // Oracle O5: infantry entering provinces 1 to 3 infrastructure levels below the maximum moved at full speed, so
    // `INFRASTRUCTURE_MOVEMENT_SPEED_IMPACT` is not applied here.
    let mut modifier = Fixed::ZERO;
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
    (speed * factor).checked_div(Fixed::from_int(SPEED_DIVISOR)).unwrap_or(Fixed::ZERO)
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
            let rate = hourly_progress(world, mv, id, next);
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
            // Arrival. Oracle O5: progress beyond the edge carries over to the next one (24.17003 on an edge of 24
            // left 0.17003). Guess: at most one province a hour; what is left at the end of the path is dropped.
            m.path.remove(0);
            m.progress -= edge.cost;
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
                // Oracle O9: the state follows its provinces' victory points.
                rules.territory.update(world, next);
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
        let three = |_: i64, _: i64| Fixed::from_int(3);
        // Both ends count: 11 pixels from 0 to 10.
        assert_eq!(trace_cost((0, 0), (10, 0), three), Fixed::from_int(11));
        assert_eq!(trace_cost((5, 5), (5, -3), three), Fixed::from_int(9));
        // A diagonal is as long as its longer leg.
        assert_eq!(trace_cost((0, 0), (6, 6), three), Fixed::from_int(7));
        assert_eq!(trace_cost((3, 3), (3, 3), three), Fixed::ONE);
        // Terrain weighs each pixel: x >= 5 costs 6 (2 after the divisor).
        let cost = |x: i64, _: i64| if x >= 5 { Fixed::from_int(6) } else { Fixed::from_int(3) };
        assert_eq!(trace_cost((0, 0), (10, 0), cost), Fixed::from_int(5 + 12));
    }

    /// Oracle O5: edges whose length the game's saves gave exactly, with each pixel's province terrain
    /// (forest and hills 1.5): 13 forest pixels 6.5, 10 and 7 hill pixels 5 and 3.5.
    #[test]
    fn oracle_o5_edge_lengths() {
        let cost = |_: i64, _: i64| Fixed::parse("1.5").unwrap_or(Fixed::ONE);
        assert_eq!(trace_cost((1598, 1552), (1610, 1552), cost), Fixed::parse("6.5").unwrap_or(Fixed::ZERO));
        assert_eq!(trace_cost((3619, 1692), (3631, 1691), cost), Fixed::parse("6.5").unwrap_or(Fixed::ZERO));
        assert_eq!(trace_cost((4909, 1239), (4900, 1236), cost), Fixed::from_int(5));
        assert_eq!(trace_cost((4848, 1183), (4842, 1178), cost), Fixed::parse("3.5").unwrap_or(Fixed::ZERO));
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
            assert_eq!(v.first().copied(), Some((0, 0)));
            assert_eq!(v.last().copied(), Some(b));
            assert_eq!(v.len() as i64, b.0.abs().max(b.1.abs()) + 1);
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
