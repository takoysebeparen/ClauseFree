//! Supply: how much supply reaches each province, and how much of what a division asks it gets (milestone M8).
//!
//! **Stage 1: availability only.** The system computes a *supplied fraction* for every division each hour and stores
//! it in [`World::supply`], and the division's stored supply in [`World::supply_store`] (its gain measured by oracle
//! O12, see [`StoredSupply`]); nothing reads them yet (penalties to speed, organisation and combat are not measured
//! and come later, and combat stays untouched: its numbers were tuned against oracle O2/O4).
//!
//! Province supply has two sources (wiki "Logistics"; tooltips of the supply map mode):
//!
//! - **State supply**, **measured by oracle O10** (`docs/CANON.md`, "State supply"): per state
//!   `INFRA_TO_SUPPLY × infrastructure level` + `AVAILABLE_MANPOWER_STATE_SUPPLY × manpower in millions` +
//!   `SUPPLY_BASE_MULT × local_supplies`, plus per victory point province `VP_TO_SUPPLY_BASE +
//!   VP_TO_SUPPLY_BONUS_CONVERSION × points`. It is shared evenly by the divisions standing in the state.
//! - **Hub supply**: each hub (a country's capital and its supply nodes) gives a flow that falls with every province
//!   it travels; a province's hub supply is the sum over the country's hubs. **Fitted, not measured exactly**
//!   (oracle O11, 18 samples, `oracle/data/o11_hub_samples.tsv`, error up to about 0.15): the hub gives
//!   `START` in its own province (capital: `CAPITAL_INITIAL_SUPPLY_FLOW + MAX_RAILWAY_LEVEL ×
//!   NODE_FLOW_BONUS_PER_RAIL_LEVEL` = 6.70, seen in two countries; node: `NODE_INITIAL_SUPPLY_FLOW + bottleneck
//!   railway level to the capital × NODE_FLOW_BONUS_PER_RAIL_LEVEL`, seen at three nodes) and entering the i-th
//!   province costs `(start_penalty + added_penalty × (i - 1)) × (1 - SUPPLY_FLOW_DROP_REDUCTION_AT_MAX_INFRA ×
//!   infrastructure / maximum) × (1 + terrain supply_flow_penalty_factor)`, the infrastructure being that of the state
//!   the flow **leaves**; the cheapest path counts.
//!
//! A division's demand is its `supply_consumption`; its supplied fraction is `min(1, (state share + hub share) /
//! demand)`, the hub share being the province's hub supply split evenly between the country's divisions in the
//! province.
//!
//! **Guesses and simplifications** (all in `docs/CANON.md`, "Supply hub flow (partial)"): the terrain term, the
//! logistic distance curve of the defines is not used (not identifiable from the samples); rivers cost nothing and
//! cannot carry a railway (`RIVER_RAILWAY_LEVEL`); flow passes only provinces the hub's country controls and there are no
//! allies yet; a node counts only while a railway of provinces the country controls joins it to the capital; the
//! capital province is the capital state's province with the most victory points; no throughput limit of the
//! railway (`RAILWAY_BASE_FLOW` + per level); no weather, motorisation, damaged infrastructure or air supply; a
//! state's supply goes to its controller's divisions only, with no split of a contested state; the occupier's
//! population factor `NON_CORE_MANPOWER_STATE_SUPPLY` applies when the controller is not the owner; surplus supply is
//! not passed to other divisions; a flow below `SUPPLY_FLOW_REDUCTION_THRESHOLD` is dropped; no stored supply
//! (`SUPPLY_GRACE`): the fraction follows the hour's availability at once.
//!
//! Runs hourly, recomputed from scratch from the world (no hidden state).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

use common::Fixed;
use data::provinces::ProvinceId;
use data::states::StateId;
use data::{Database, Tag};

use crate::army::DivisionId;
use crate::movement::{MissingDefine, Network};
use crate::world::World;
use crate::{Pulse, Rules, System};

/// The most steps a flow is followed; the penalties grow by a fixed amount a step, so it ends long before.
const MAX_STEPS: i64 = 32;

/// Constants from the defines and the static data supply needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupplyRules {
    /// `CAPITAL_INITIAL_SUPPLY_FLOW`.
    pub capital_flow: Fixed,
    /// `CAPITAL_STARTING_PENALTY_PER_PROVINCE`.
    pub capital_start_penalty: Fixed,
    /// `CAPITAL_ADDED_PENALTY_PER_PROVINCE`.
    pub capital_added_penalty: Fixed,
    /// `NODE_INITIAL_SUPPLY_FLOW`.
    pub node_flow: Fixed,
    /// `NODE_STARTING_PENALTY_PER_PROVINCE`.
    pub node_start_penalty: Fixed,
    /// `NODE_ADDED_PENALTY_PER_PROVINCE`.
    pub node_added_penalty: Fixed,
    /// `NODE_FLOW_BONUS_PER_RAIL_LEVEL`.
    pub rail_bonus: Fixed,
    /// `MAX_RAILWAY_LEVEL`.
    pub max_rail_level: i64,
    /// `SUPPLY_FLOW_DROP_REDUCTION_AT_MAX_INFRA`.
    pub infra_drop_reduction: Fixed,
    /// `SUPPLY_FLOW_REDUCTION_THRESHOLD`.
    pub flow_threshold: Fixed,
    /// `INFRA_TO_SUPPLY`.
    pub infra_to_supply: Fixed,
    /// `VP_TO_SUPPLY_BASE`.
    pub vp_base: Fixed,
    /// `VP_TO_SUPPLY_BONUS_CONVERSION`.
    pub vp_bonus: Fixed,
    /// `SUPPLY_BASE_MULT`.
    pub base_mult: Fixed,
    /// `AVAILABLE_MANPOWER_STATE_SUPPLY`.
    pub population_factor: Fixed,
    /// `NON_CORE_MANPOWER_STATE_SUPPLY`.
    pub occupier_population_factor: Fixed,
    /// The highest infrastructure level ([`Network::infrastructure_max`]).
    pub infrastructure_max: i64,
    /// Infrastructure level of each state at the start (the building marked `infrastructure = yes`).
    pub state_infrastructure: BTreeMap<StateId, i64>,
    /// `manpower` of each state.
    pub state_manpower: BTreeMap<StateId, i64>,
    /// `local_supplies` of each state.
    pub local_supplies: BTreeMap<StateId, Fixed>,
    /// `supply_flow_penalty_factor` of the terrain of each province.
    pub terrain_penalty: BTreeMap<ProvinceId, Fixed>,
    /// The capital province of each country whose history names a capital state.
    pub capitals: BTreeMap<Tag, ProvinceId>,
    /// The supply nodes of `map/supply_nodes.txt` (sorted, without duplicates).
    pub nodes: Vec<ProvinceId>,
    /// Railway links of each province, with the level (the highest where lines share a link), in both directions.
    pub rails: BTreeMap<ProvinceId, Vec<(ProvinceId, i64)>>,
    /// `NMilitary.SUPPLY_GRACE`: the hours of supply a division carries at the start (72, "troops always carry 3
    /// days of food and supply").
    pub grace: Fixed,
    /// `ARMY_SUPPLY_RATIO_STARTING_GAIN`.
    pub starting_gain: Fixed,
    /// `ARMY_SUPPLY_RATIO_SPEED_GAIN_PER_HOUR`.
    pub gain_speed: Fixed,
    /// `ARMY_MAX_SUPPLY_RATIO_GAIN_PER_HOUR`.
    pub max_gain: Fixed,
    /// The province graph as arrays for the daily flows; built by [`SupplyRules::build_dense`] (empty until then).
    pub dense: Dense,
}

/// What a division has stored beyond the hour's supply (oracle O12: the saves' `army_current_supply_ratio` and
/// `supply_gain`). Measured: a fully supplied division starts at [`SupplyRules::grace`] hours and gains `gain` hours
/// each hour, `gain` rising by `ARMY_SUPPLY_RATIO_SPEED_GAIN_PER_HOUR` each hour up to
/// `ARMY_MAX_SUPPLY_RATIO_GAIN_PER_HOUR`, until `STORED_SUPPLY_CAP` times the grace (108 hours).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredSupply {
    pub hours: Fixed,
    pub gain: Fixed,
}

impl crate::hash::StateHash for StoredSupply {
    fn hash_into(&self, h: &mut crate::hash::StateHasher) {
        self.hours.hash_into(h);
        self.gain.hash_into(h);
    }
}

/// The most hours a division stores, as a multiple of the grace: 108 / 72 in every German division of the start save
/// (oracle O12; the wiki says "the base amount of stored supply is 150%"). Some divisions of other countries show
/// 156: not explained (the wiki ties extra hours to special forces technologies), not modelled.
pub const STORED_SUPPLY_CAP: Fixed = Fixed::from_raw(Fixed::SCALE * 3 / 2);

impl SupplyRules {
    /// The most hours of stored supply.
    pub fn stored_cap(&self) -> Fixed {
        self.grace * STORED_SUPPLY_CAP
    }

    /// A division's store after one hour in which it got `fraction` of its demand.
    ///
    /// **Measured (O12)**, fully supplied: the gain rises by `gain_speed` (to `max_gain`) and the hours rise by the
    /// gain, up to the cap. **Guess (not measured)**, short of supply: the gain falls back to `starting_gain` and the
    /// stored hours fall by `(1 - fraction) × grace / 24` an hour, the define's comment "they will lose up to 100%
    /// supply every day depending on how bad supply flow is" read with 100% = the grace.
    pub fn next_store(&self, store: StoredSupply, fraction: Fixed) -> StoredSupply {
        if fraction >= Fixed::ONE {
            let mut gain = store.gain + self.gain_speed;
            if gain > self.max_gain {
                gain = self.max_gain;
            }
            let mut hours = store.hours + gain;
            let cap = self.stored_cap();
            if hours > cap {
                hours = cap;
            }
            StoredSupply { hours, gain }
        } else {
            let day = Fixed::from_int(24);
            let loss = ((Fixed::ONE - fraction) * self.grace).checked_div(day).unwrap_or(Fixed::ZERO);
            let hours = if store.hours > loss { store.hours - loss } else { Fixed::ZERO };
            StoredSupply { hours, gain: self.starting_gain }
        }
    }

    /// The store of a division that has just been created.
    pub fn new_store(&self) -> StoredSupply {
        StoredSupply { hours: self.grace, gain: self.starting_gain }
    }
}

/// One supply hub: where it stands, what it gives there and how fast its flow falls (the `CAPITAL_*` or `NODE_*`
/// defines).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hub {
    pub province: ProvinceId,
    pub start: Fixed,
    pub start_penalty: Fixed,
    pub added_penalty: Fixed,
}

/// The parts of a state's supply that do not depend on its victory points (what the tooltip lists).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StateParts {
    pub infrastructure: Fixed,
    pub population: Fixed,
    /// `local_supplies` × `SUPPLY_BASE_MULT` ("base value" in the tooltip).
    pub base: Fixed,
}

impl StateParts {
    pub fn total(&self) -> Fixed {
        self.infrastructure + self.population + self.base
    }
}

impl SupplyRules {
    pub fn from_database(db: &Database, network: &Network) -> Result<SupplyRules, MissingDefine> {
        let number = |name: &str| {
            let path = format!("NDefines.NSupply.{name}");
            db.defines.number(&path).ok_or(MissingDefine(path))
        };
        let mut state_infrastructure = BTreeMap::new();
        let mut state_manpower = BTreeMap::new();
        let mut local_supplies = BTreeMap::new();
        let mut capitals = BTreeMap::new();
        let mut capital_provinces: BTreeMap<StateId, ProvinceId> = BTreeMap::new();
        for (id, st) in &db.states.by_id {
            let level =
                st.history.buildings.state.iter().find(|b| b.building == "infrastructure").map_or(0, |b| b.level);
            state_infrastructure.insert(*id, level);
            state_manpower.insert(*id, st.manpower.unwrap_or(0));
            if let Some(s) = st.local_supplies {
                local_supplies.insert(*id, s);
            }
            // Guess: the capital province is the state's province with the most victory points (lowest id on a tie).
            let mut best: Option<(Fixed, ProvinceId)> = None;
            for (p, points) in &st.history.victory_points {
                let better = match best {
                    None => true,
                    Some((bp, bid)) => *points > bp || (*points == bp && *p < bid),
                };
                if better && st.provinces.contains(p) {
                    best = Some((*points, *p));
                }
            }
            if let Some((_, p)) = best {
                capital_provinces.insert(*id, p);
            }
        }
        for tag in db.countries.by_tag.keys() {
            let capital = db.country_history.get(*tag).and_then(|h| h.capital);
            if let Some(p) = capital.and_then(|s| capital_provinces.get(&s)) {
                capitals.insert(*tag, *p);
            }
        }
        let mut terrain_penalty = BTreeMap::new();
        for (id, def) in &db.provinces.by_id {
            let penalty = db.terrain.get(&def.terrain).and_then(|c| c.supply_flow_penalty_factor);
            if let Some(f) = penalty {
                terrain_penalty.insert(*id, f);
            }
        }
        let mut nodes: Vec<ProvinceId> = db.supply.nodes.iter().map(|n| n.province).collect();
        nodes.sort();
        nodes.dedup();
        let mut rails: BTreeMap<ProvinceId, Vec<(ProvinceId, i64)>> = BTreeMap::new();
        for line in &db.supply.railways {
            for pair in line.provinces.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if a == b {
                    continue;
                }
                for (from, to) in [(a, b), (b, a)] {
                    let links = rails.entry(from).or_default();
                    match links.iter_mut().find(|(p, _)| *p == to) {
                        Some(link) => link.1 = link.1.max(i64::from(line.level)),
                        None => links.push((to, i64::from(line.level))),
                    }
                }
            }
        }
        for links in rails.values_mut() {
            links.sort();
        }
        let grace_path = "NDefines.NMilitary.SUPPLY_GRACE".to_string();
        let grace = db.defines.number(&grace_path).ok_or(MissingDefine(grace_path))?;
        Ok(SupplyRules {
            grace,
            starting_gain: number("ARMY_SUPPLY_RATIO_STARTING_GAIN")?,
            gain_speed: number("ARMY_SUPPLY_RATIO_SPEED_GAIN_PER_HOUR")?,
            max_gain: number("ARMY_MAX_SUPPLY_RATIO_GAIN_PER_HOUR")?,
            dense: Dense::default(),
            capital_flow: number("CAPITAL_INITIAL_SUPPLY_FLOW")?,
            capital_start_penalty: number("CAPITAL_STARTING_PENALTY_PER_PROVINCE")?,
            capital_added_penalty: number("CAPITAL_ADDED_PENALTY_PER_PROVINCE")?,
            node_flow: number("NODE_INITIAL_SUPPLY_FLOW")?,
            node_start_penalty: number("NODE_STARTING_PENALTY_PER_PROVINCE")?,
            node_added_penalty: number("NODE_ADDED_PENALTY_PER_PROVINCE")?,
            rail_bonus: number("NODE_FLOW_BONUS_PER_RAIL_LEVEL")?,
            max_rail_level: number("MAX_RAILWAY_LEVEL")?.trunc(),
            infra_drop_reduction: number("SUPPLY_FLOW_DROP_REDUCTION_AT_MAX_INFRA")?,
            flow_threshold: number("SUPPLY_FLOW_REDUCTION_THRESHOLD")?,
            infra_to_supply: number("INFRA_TO_SUPPLY")?,
            vp_base: number("VP_TO_SUPPLY_BASE")?,
            vp_bonus: number("VP_TO_SUPPLY_BONUS_CONVERSION")?,
            base_mult: number("SUPPLY_BASE_MULT")?,
            population_factor: number("AVAILABLE_MANPOWER_STATE_SUPPLY")?,
            occupier_population_factor: number("NON_CORE_MANPOWER_STATE_SUPPLY")?,
            infrastructure_max: network.infrastructure_max,
            state_infrastructure,
            state_manpower,
            local_supplies,
            terrain_penalty,
            capitals,
            nodes,
            rails,
        })
    }

    /// What a state gives without its victory points. `occupied`: its controller is not its owner (then the
    /// population term uses `NON_CORE_MANPOWER_STATE_SUPPLY`; a guess, the define's comment says "controlled by an
    /// occupier").
    pub fn state_parts(&self, state: StateId, occupied: bool) -> StateParts {
        let level = self.state_infrastructure.get(&state).copied().unwrap_or(0);
        let manpower = self.state_manpower.get(&state).copied().unwrap_or(0);
        let factor = if occupied { self.occupier_population_factor } else { self.population_factor };
        let million = Fixed::from_int(1_000_000);
        let population = (Fixed::from_int(manpower) * factor).checked_div(million).unwrap_or(Fixed::ZERO);
        StateParts {
            infrastructure: Fixed::from_int(level) * self.infra_to_supply,
            population,
            base: self.local_supplies.get(&state).copied().unwrap_or(Fixed::ZERO) * self.base_mult,
        }
    }

    /// What one victory province gives.
    pub fn victory_supply(&self, points: Fixed) -> Fixed {
        self.vp_base + self.vp_bonus * points
    }

    /// The supply the divisions of `tag` can draw in `state`: the state's own supply if `tag` controls it, plus its
    /// victory provinces that `tag` holds.
    pub fn state_supply(&self, world: &World, rules: &Rules, state: StateId, tag: Tag) -> Fixed {
        let mut total = Fixed::ZERO;
        if let Some(s) = world.states.get(&state).filter(|s| s.controller == Some(tag)) {
            total += self.state_parts(state, s.owner != s.controller).total();
        }
        if let Some(provinces) = rules.territory.provinces.get(&state) {
            for p in provinces.iter().filter(|p| world.province_control.get(p) == Some(&tag)) {
                if let Some(points) = rules.territory.victory_points.get(p) {
                    total += self.victory_supply(*points);
                }
            }
        }
        total
    }

    /// The infrastructure level of the state a province lies in.
    fn infrastructure_at(&self, rules: &Rules, province: ProvinceId) -> i64 {
        rules.territory.state_of.get(&province).and_then(|s| self.state_infrastructure.get(s)).copied().unwrap_or(0)
    }

    /// The flow of one hub: its supply in each province it reaches, through provinces `tag` controls.
    pub fn flow(&self, world: &World, rules: &Rules, tag: Tag, hub: Hub) -> BTreeMap<ProvinceId, Fixed> {
        let Hub { province: hub, start, start_penalty, added_penalty } = hub;
        let mut best: BTreeMap<ProvinceId, Fixed> = BTreeMap::new();
        if world.province_control.get(&hub) != Some(&tag) {
            return best;
        }
        best.insert(hub, Fixed::ZERO);
        let mut frontier: BTreeMap<ProvinceId, Fixed> = BTreeMap::new();
        frontier.insert(hub, Fixed::ZERO);
        let max_level = Fixed::from_int(self.infrastructure_max.max(1));
        for step in 1..=MAX_STEPS {
            let base = start_penalty + added_penalty * Fixed::from_int(step - 1);
            let mut next: BTreeMap<ProvinceId, Fixed> = BTreeMap::new();
            for (from, cost) in &frontier {
                let Some(node) = rules.network.nodes.get(from) else { continue };
                let level = Fixed::from_int(self.infrastructure_at(rules, *from));
                let reduction = self.infra_drop_reduction * level.checked_div(max_level).unwrap_or(Fixed::ZERO);
                let leaving = base * (Fixed::ONE - reduction);
                for edge in &node.edges {
                    let to = edge.to;
                    if world.province_control.get(&to) != Some(&tag) {
                        continue;
                    }
                    let terrain = self.terrain_penalty.get(&to).copied().unwrap_or(Fixed::ZERO);
                    let mut penalty = leaving * (Fixed::ONE + terrain);
                    if penalty < Fixed::ZERO {
                        penalty = Fixed::ZERO;
                    }
                    let total = *cost + penalty;
                    if start - total < self.flow_threshold {
                        continue;
                    }
                    let slot = next.entry(to).or_insert(total);
                    if total < *slot {
                        *slot = total;
                    }
                }
            }
            if next.is_empty() {
                break;
            }
            for (p, c) in &next {
                let slot = best.entry(*p).or_insert(*c);
                if *c < *slot {
                    *slot = *c;
                }
            }
            frontier = next;
        }
        best.into_iter().map(|(p, cost)| (p, start - cost)).collect()
    }

    /// The highest railway level that links each province to `capital` through provinces `tag` controls (the weakest
    /// link of the best path); the capital itself counts as the maximum level.
    pub fn rail_levels(&self, world: &World, tag: Tag, capital: ProvinceId) -> BTreeMap<ProvinceId, i64> {
        #[derive(PartialEq, Eq)]
        struct Item(i64, ProvinceId);
        impl Ord for Item {
            fn cmp(&self, other: &Item) -> Ordering {
                self.0.cmp(&other.0).then_with(|| other.1.cmp(&self.1))
            }
        }
        impl PartialOrd for Item {
            fn partial_cmp(&self, other: &Item) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }
        let mut best: BTreeMap<ProvinceId, i64> = BTreeMap::new();
        let mut heap = BinaryHeap::new();
        best.insert(capital, self.max_rail_level);
        heap.push(Item(self.max_rail_level, capital));
        while let Some(Item(level, p)) = heap.pop() {
            if best.get(&p).is_some_and(|b| *b > level) {
                continue;
            }
            let Some(links) = self.rails.get(&p) else { continue };
            for (q, l) in links {
                if world.province_control.get(q) != Some(&tag) {
                    continue;
                }
                let through = level.min(*l);
                if best.get(q).is_none_or(|b| through > *b) {
                    best.insert(*q, through);
                    heap.push(Item(through, *q));
                }
            }
        }
        best
    }

    /// The flow of the capital hub of `tag` alone; empty when it has none under its control.
    pub fn capital_flow(&self, world: &World, rules: &Rules, tag: Tag) -> BTreeMap<ProvinceId, Fixed> {
        let Some(capital) = self.capitals.get(&tag).copied() else { return BTreeMap::new() };
        let hub = Hub {
            province: capital,
            start: self.capital_flow + Fixed::from_int(self.max_rail_level) * self.rail_bonus,
            start_penalty: self.capital_start_penalty,
            added_penalty: self.capital_added_penalty,
        };
        self.flow(world, rules, tag, hub)
    }

    /// The hub supply `tag` has in each province: the sum of the flows of its capital and of its nodes that a
    /// railway joins to the capital. Empty when `tag` has no capital province under its control.
    pub fn hub_supply(&self, world: &World, rules: &Rules, tag: Tag) -> BTreeMap<ProvinceId, Fixed> {
        let mut total: BTreeMap<ProvinceId, Fixed> = BTreeMap::new();
        let Some(capital) = self.capitals.get(&tag).copied() else { return total };
        if world.province_control.get(&capital) != Some(&tag) {
            return total;
        }
        for (p, v) in self.capital_flow(world, rules, tag) {
            *total.entry(p).or_insert(Fixed::ZERO) += v;
        }
        let levels = self.rail_levels(world, tag, capital);
        for node in &self.nodes {
            if *node == capital {
                continue;
            }
            let Some(level) = levels.get(node).copied().filter(|l| *l > 0) else { continue };
            let node_hub = Hub {
                province: *node,
                start: self.node_flow + Fixed::from_int(level) * self.rail_bonus,
                start_penalty: self.node_start_penalty,
                added_penalty: self.node_added_penalty,
            };
            let flow = self.flow(world, rules, tag, node_hub);
            for (p, v) in flow {
                *total.entry(p).or_insert(Fixed::ZERO) += v;
            }
        }
        total
    }
}

/// The province graph of the flows as plain arrays (indexes, not ids), built once from the network: the flows of
/// about 700 hubs a day are the costly part of supply, and `BTreeMap`s made them 22 ms.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dense {
    /// Province ids in index order (sorted).
    pub ids: Vec<ProvinceId>,
    pub index: BTreeMap<ProvinceId, u32>,
    /// Neighbours of each province, by index, in the network's order.
    pub edges: Vec<Vec<u32>>,
    /// `1 - SUPPLY_FLOW_DROP_REDUCTION_AT_MAX_INFRA × infrastructure / maximum` of the province's state: what a flow
    /// leaving the province keeps of each step's cost.
    pub leave: Vec<Fixed>,
    /// `1 + supply_flow_penalty_factor` of the province's terrain: what entering it multiplies the step's cost by.
    pub enter: Vec<Fixed>,
}

/// Buffers reused between flows (no allocation per hub).
struct Scratch {
    best: Vec<Fixed>,
    touched: Vec<u32>,
    next: Vec<Fixed>,
    next_touched: Vec<u32>,
    frontier: Vec<(u32, Fixed)>,
}

impl Scratch {
    fn new(n: usize) -> Scratch {
        Scratch {
            best: vec![Fixed::MAX; n],
            touched: Vec::new(),
            next: vec![Fixed::MAX; n],
            next_touched: Vec::new(),
            frontier: Vec::new(),
        }
    }
}

impl SupplyRules {
    /// The arrays for the flows, from the movement network and the states' provinces.
    pub fn build_dense(&self, network: &Network, territory: &crate::control::Territory) -> Dense {
        let mut dense = Dense::default();
        for id in network.nodes.keys() {
            dense.index.insert(*id, dense.ids.len() as u32);
            dense.ids.push(*id);
        }
        let max_level = Fixed::from_int(self.infrastructure_max.max(1));
        for id in &dense.ids {
            let node = &network.nodes[id];
            dense.edges.push(node.edges.iter().filter_map(|e| dense.index.get(&e.to).copied()).collect());
            let level = territory.state_of.get(id).and_then(|s| self.state_infrastructure.get(s)).copied().unwrap_or(0);
            let reduction =
                self.infra_drop_reduction * Fixed::from_int(level).checked_div(max_level).unwrap_or(Fixed::ZERO);
            dense.leave.push(Fixed::ONE - reduction);
            dense.enter.push(Fixed::ONE + self.terrain_penalty.get(id).copied().unwrap_or(Fixed::ZERO));
        }
        dense
    }

    /// [`SupplyRules::flow`] on the arrays: the supply of one hub is left in `scratch.best` (cost, not supply) for
    /// the provinces in `scratch.touched`. `control` is the controller of each index.
    fn flow_dense(&self, control: &[Option<Tag>], tag: Tag, hub: Hub, scratch: &mut Scratch) {
        let dense = &self.dense;
        let Some(start_index) = dense.index.get(&hub.province).copied() else { return };
        if control[start_index as usize] != Some(tag) {
            return;
        }
        scratch.best[start_index as usize] = Fixed::ZERO;
        scratch.touched.push(start_index);
        scratch.frontier.clear();
        scratch.frontier.push((start_index, Fixed::ZERO));
        for step in 1..=MAX_STEPS {
            let base = hub.start_penalty + hub.added_penalty * Fixed::from_int(step - 1);
            for k in 0..scratch.frontier.len() {
                let (from, cost) = scratch.frontier[k];
                let leaving = base * dense.leave[from as usize];
                for &to in &dense.edges[from as usize] {
                    if control[to as usize] != Some(tag) {
                        continue;
                    }
                    let mut penalty = leaving * dense.enter[to as usize];
                    if penalty < Fixed::ZERO {
                        penalty = Fixed::ZERO;
                    }
                    let total = cost + penalty;
                    if hub.start - total < self.flow_threshold {
                        continue;
                    }
                    let slot = &mut scratch.next[to as usize];
                    if *slot == Fixed::MAX {
                        scratch.next_touched.push(to);
                        *slot = total;
                    } else if total < *slot {
                        *slot = total;
                    }
                }
            }
            if scratch.next_touched.is_empty() {
                break;
            }
            scratch.frontier.clear();
            for k in 0..scratch.next_touched.len() {
                let to = scratch.next_touched[k];
                let cost = scratch.next[to as usize];
                scratch.next[to as usize] = Fixed::MAX;
                scratch.frontier.push((to, cost));
                let slot = &mut scratch.best[to as usize];
                if *slot == Fixed::MAX {
                    scratch.touched.push(to);
                    *slot = cost;
                } else if cost < *slot {
                    *slot = cost;
                }
            }
            scratch.next_touched.clear();
        }
    }

    /// [`SupplyRules::hub_supply`] on the arrays; the result is the same.
    fn hub_supply_dense(
        &self,
        world: &World,
        control: &[Option<Tag>],
        tag: Tag,
        scratch: &mut Scratch,
        total: &mut [Fixed],
        total_touched: &mut Vec<u32>,
    ) -> BTreeMap<ProvinceId, Fixed> {
        let mut out = BTreeMap::new();
        let Some(capital) = self.capitals.get(&tag).copied() else { return out };
        if world.province_control.get(&capital) != Some(&tag) {
            return out;
        }
        let mut hubs: Vec<Hub> = vec![Hub {
            province: capital,
            start: self.capital_flow + Fixed::from_int(self.max_rail_level) * self.rail_bonus,
            start_penalty: self.capital_start_penalty,
            added_penalty: self.capital_added_penalty,
        }];
        let levels = self.rail_levels(world, tag, capital);
        for node in &self.nodes {
            if *node == capital {
                continue;
            }
            let Some(level) = levels.get(node).copied().filter(|l| *l > 0) else { continue };
            hubs.push(Hub {
                province: *node,
                start: self.node_flow + Fixed::from_int(level) * self.rail_bonus,
                start_penalty: self.node_start_penalty,
                added_penalty: self.node_added_penalty,
            });
        }
        for hub in hubs {
            self.flow_dense(control, tag, hub, scratch);
            for k in 0..scratch.touched.len() {
                let i = scratch.touched[k] as usize;
                let supply = hub.start - scratch.best[i];
                scratch.best[i] = Fixed::MAX;
                if total[i] == Fixed::MAX {
                    total[i] = supply;
                    total_touched.push(i as u32);
                } else {
                    total[i] += supply;
                }
            }
            scratch.touched.clear();
        }
        for &i in total_touched.iter() {
            out.insert(self.dense.ids[i as usize], total[i as usize]);
            total[i as usize] = Fixed::MAX;
        }
        total_touched.clear();
        out
    }
}

/// The stored supply of the divisions of a new world: every division starts with the grace and the starting gain
/// (oracle O12: 72 hours, gain 0 in the start save). Empty when the defines are missing.
pub fn start_store(db: &Database, divisions: impl Iterator<Item = DivisionId>) -> BTreeMap<DivisionId, StoredSupply> {
    let grace = db.defines.number("NDefines.NMilitary.SUPPLY_GRACE");
    let gain = db.defines.number("NDefines.NSupply.ARMY_SUPPLY_RATIO_STARTING_GAIN");
    match (grace, gain) {
        (Some(hours), Some(gain)) => divisions.map(|id| (id, StoredSupply { hours, gain })).collect(),
        _ => BTreeMap::new(),
    }
}

/// The hub supply of every country that has a capital under its control.
pub fn hub_tables(world: &World, rules: &Rules) -> BTreeMap<Tag, BTreeMap<ProvinceId, Fixed>> {
    let Some(sr) = rules.supply.as_ref() else { return BTreeMap::new() };
    let mut tables = BTreeMap::new();
    let n = sr.dense.ids.len();
    let control: Vec<Option<Tag>> = sr.dense.ids.iter().map(|p| world.province_control.get(p).copied()).collect();
    let mut scratch = Scratch::new(n);
    let mut total = vec![Fixed::MAX; n];
    let mut total_touched: Vec<u32> = Vec::new();
    for tag in sr.capitals.keys() {
        let table = if n == 0 {
            // No arrays built (hand-made rules): the reference version.
            sr.hub_supply(world, rules, *tag)
        } else {
            sr.hub_supply_dense(world, &control, *tag, &mut scratch, &mut total, &mut total_touched)
        };
        if !table.is_empty() {
            tables.insert(*tag, table);
        }
    }
    tables
}

/// Recomputes the hub supply of every country once a day into [`World::hub_supply`] (the flows of about 700 hubs are
/// the costly part; a province taken during the day changes them from the next day: a guess, the original does it
/// continuously).
pub struct HubSupply;

impl System for HubSupply {
    fn name(&self) -> &str {
        "hub supply"
    }

    fn pulse(&self) -> Pulse {
        Pulse::Daily
    }

    fn run(&self, world: &mut World, rules: &Rules) {
        world.hub_supply = hub_tables(world, rules);
    }
}

/// Computes every division's supplied fraction each hour into [`World::supply`], from the day's hub tables (made
/// on the spot while there are none yet, at the start).
pub struct Supplying;

impl System for Supplying {
    fn name(&self) -> &str {
        "supply"
    }

    fn pulse(&self) -> Pulse {
        Pulse::Hourly
    }

    fn run(&self, world: &mut World, rules: &Rules) {
        let Some(sr) = rules.supply.as_ref() else {
            world.supply.clear();
            world.hub_supply.clear();
            world.supply_store.clear();
            return;
        };
        if world.hub_supply.is_empty() {
            world.hub_supply = hub_tables(world, rules);
        }
        let mut by_owner: BTreeMap<Tag, Vec<DivisionId>> = BTreeMap::new();
        for (id, d) in &world.divisions {
            by_owner.entry(d.owner).or_default().push(*id);
        }
        let mut result: BTreeMap<DivisionId, Fixed> = BTreeMap::new();
        for (tag, ids) in &by_owner {
            let empty = BTreeMap::new();
            let hubs = world.hub_supply.get(tag).unwrap_or(&empty);
            let mut in_state: BTreeMap<StateId, i64> = BTreeMap::new();
            let mut in_province: BTreeMap<ProvinceId, i64> = BTreeMap::new();
            for id in ids {
                let d = &world.divisions[id];
                *in_province.entry(d.location).or_insert(0) += 1;
                if let Some(s) = rules.territory.state_of.get(&d.location) {
                    *in_state.entry(*s).or_insert(0) += 1;
                }
            }
            let mut state_supply: BTreeMap<StateId, Fixed> = BTreeMap::new();
            for id in ids {
                let d = &world.divisions[id];
                let demand =
                    world.templates.get(d.template.0 as usize).map_or(Fixed::ZERO, |t| t.stats.supply_consumption);
                if demand <= Fixed::ZERO {
                    result.insert(*id, Fixed::ONE);
                    continue;
                }
                let mut supplied = Fixed::ZERO;
                if let Some(s) = rules.territory.state_of.get(&d.location).copied() {
                    let total = *state_supply.entry(s).or_insert_with(|| sr.state_supply(world, rules, s, *tag));
                    let units = Fixed::from_int(in_state.get(&s).copied().unwrap_or(1).max(1));
                    supplied += total.checked_div(units).unwrap_or(Fixed::ZERO);
                }
                if let Some(h) = hubs.get(&d.location) {
                    let units = Fixed::from_int(in_province.get(&d.location).copied().unwrap_or(1).max(1));
                    supplied += h.checked_div(units).unwrap_or(Fixed::ZERO);
                }
                let fraction = supplied.checked_div(demand).unwrap_or(Fixed::ONE);
                result.insert(*id, if fraction > Fixed::ONE { Fixed::ONE } else { fraction });
            }
        }
        let mut store: BTreeMap<DivisionId, StoredSupply> = BTreeMap::new();
        for (id, fraction) in &result {
            let before = world.supply_store.get(id).copied().unwrap_or_else(|| sr.new_store());
            store.insert(*id, sr.next_store(before, *fraction));
        }
        world.supply = result;
        world.supply_store = store;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movement::{Edge, Node};
    use crate::time::GameTime;
    use crate::world::World;

    fn f(text: &str) -> Fixed {
        Fixed::parse(text).unwrap_or_else(|e| panic!("{text}: {e:?}"))
    }

    fn tag(text: &str) -> Tag {
        Tag::parse(text).unwrap_or_else(|| panic!("tag {text}"))
    }

    /// The base game's values (read 2026-12-11) on a line of provinces 1 - 2 - 3 - 4 - 5 in one state.
    fn line() -> (SupplyRules, Rules, World) {
        let ids: Vec<ProvinceId> = (1..=5).map(ProvinceId).collect();
        let mut network = Network { infrastructure_max: 5, ..Network::default() };
        for (i, id) in ids.iter().enumerate() {
            let mut edges = Vec::new();
            if i > 0 {
                edges.push(Edge { to: ids[i - 1], cost: Fixed::ONE });
            }
            if i + 1 < ids.len() {
                edges.push(Edge { to: ids[i + 1], cost: Fixed::ONE });
            }
            network
                .nodes
                .insert(*id, Node { centre: (i as i64, 0), terrain_attack: Fixed::ZERO, infrastructure_gap: 0, edges });
        }
        let mut rules = Rules { network, ..Rules::default() };
        for id in &ids {
            rules.territory.state_of.insert(*id, StateId(1));
        }
        rules.territory.provinces.insert(StateId(1), ids.clone());
        let supply = SupplyRules {
            capital_flow: f("5"),
            capital_start_penalty: f("0.5"),
            capital_added_penalty: f("1.2"),
            node_flow: f("2.8"),
            node_start_penalty: f("0.5"),
            node_added_penalty: f("0.7"),
            rail_bonus: f("0.34"),
            max_rail_level: 5,
            infra_drop_reduction: f("0.3"),
            flow_threshold: f("0.1"),
            infra_to_supply: f("0.3"),
            vp_base: f("0.2"),
            vp_bonus: f("0.05"),
            base_mult: f("0.2"),
            population_factor: f("0.18"),
            occupier_population_factor: f("0.2"),
            infrastructure_max: 5,
            state_infrastructure: [(StateId(1), 0)].into(),
            state_manpower: [(StateId(1), 2_000_000)].into(),
            local_supplies: [(StateId(1), f("3"))].into(),
            terrain_penalty: BTreeMap::new(),
            capitals: [(tag("AAA"), ids[0])].into(),
            nodes: vec![ids[2]],
            rails: BTreeMap::new(),
            grace: f("72"),
            starting_gain: f("0"),
            gain_speed: f("0.01"),
            max_gain: f("0.15"),
            dense: Dense::default(),
        };
        let mut world = World::empty(GameTime(0), 1);
        for id in &ids {
            world.province_control.insert(*id, tag("AAA"));
        }
        (supply, rules, world)
    }

    fn hub(supply: &SupplyRules) -> Hub {
        Hub {
            province: ProvinceId(1),
            start: f("6.7"),
            start_penalty: supply.capital_start_penalty,
            added_penalty: supply.capital_added_penalty,
        }
    }

    #[test]
    fn flow_falls_by_the_start_penalty_plus_the_added_penalty_each_step() {
        let (supply, rules, world) = line();
        let flow = supply.flow(&world, &rules, tag("AAA"), hub(&supply));
        let at = |p: u32| flow.get(&ProvinceId(p)).copied();
        // 6.7, then minus 0.5, 1.7, 2.9; the fifth step (4.1) would leave less than the threshold.
        assert_eq!(at(1), Some(f("6.7")));
        assert_eq!(at(2), Some(f("6.2")));
        assert_eq!(at(3), Some(f("4.5")));
        assert_eq!(at(4), Some(f("1.6")));
        assert_eq!(at(5), None);
    }

    #[test]
    fn flow_stops_at_a_province_another_country_controls() {
        let (supply, rules, mut world) = line();
        world.province_control.insert(ProvinceId(3), tag("BBB"));
        let flow = supply.flow(&world, &rules, tag("AAA"), hub(&supply));
        assert_eq!(flow.keys().map(|p| p.0).collect::<Vec<_>>(), [1, 2]);
        assert!(supply.flow(&world, &rules, tag("BBB"), hub(&supply)).is_empty(), "the hub is not theirs");
    }

    #[test]
    fn infrastructure_of_the_state_the_flow_leaves_shortens_the_drop() {
        let (mut supply, rules, world) = line();
        supply.state_infrastructure.insert(StateId(1), 5);
        // Level 5 of 5 takes 30% off every step: 0.5 x 0.7 = 0.35.
        let flow = supply.flow(&world, &rules, tag("AAA"), hub(&supply));
        assert_eq!(flow.get(&ProvinceId(2)).copied(), Some(f("6.35")));
        assert_eq!(flow.get(&ProvinceId(3)).copied(), Some(f("5.16")));
    }

    #[test]
    fn terrain_penalty_scales_the_step_into_the_province() {
        let (mut supply, rules, world) = line();
        supply.terrain_penalty.insert(ProvinceId(2), f("-0.2"));
        let flow = supply.flow(&world, &rules, tag("AAA"), hub(&supply));
        // Entering province 2 costs 0.5 x 0.8 = 0.4 (cities make supply travel better).
        assert_eq!(flow.get(&ProvinceId(2)).copied(), Some(f("6.3")));
    }

    #[test]
    fn railway_level_is_the_weakest_link_through_controlled_provinces() {
        let (mut supply, _rules, mut world) = line();
        let link = |a: u32, b: u32, level: i64| {
            ((ProvinceId(a), (ProvinceId(b), level)), (ProvinceId(b), (ProvinceId(a), level)))
        };
        for (a, b, level) in [(1, 2, 3), (2, 3, 2), (3, 4, 5)] {
            let (x, y) = link(a, b, level);
            supply.rails.entry(x.0).or_default().push(x.1);
            supply.rails.entry(y.0).or_default().push(y.1);
        }
        let levels = supply.rail_levels(&world, tag("AAA"), ProvinceId(1));
        assert_eq!(levels.get(&ProvinceId(1)), Some(&5));
        assert_eq!(levels.get(&ProvinceId(2)), Some(&3));
        assert_eq!(levels.get(&ProvinceId(3)), Some(&2));
        assert_eq!(levels.get(&ProvinceId(4)), Some(&2));
        world.province_control.insert(ProvinceId(2), tag("BBB"));
        let cut = supply.rail_levels(&world, tag("AAA"), ProvinceId(1));
        assert_eq!(cut.keys().map(|p| p.0).collect::<Vec<_>>(), [1], "a railway through an enemy province is cut");
    }

    #[test]
    fn a_fully_supplied_division_stores_more_each_hour_up_to_the_cap() {
        let (supply, _rules, _world) = line();
        let mut store = supply.new_store();
        assert_eq!((store.hours, store.gain), (f("72"), f("0")));
        // Oracle O12: 72.01, 72.03, 72.06, 72.10, 72.15 (the gain rises by 0.01 an hour).
        let mut seen = Vec::new();
        for _ in 0..5 {
            store = supply.next_store(store, Fixed::ONE);
            seen.push(store.hours);
        }
        assert_eq!(seen, [f("72.01"), f("72.03"), f("72.06"), f("72.1"), f("72.15")]);
        for _ in 0..2000 {
            store = supply.next_store(store, Fixed::ONE);
        }
        assert_eq!((store.hours, store.gain), (f("108"), f("0.15")), "cap 1.5 x the grace, gain at its maximum");
    }

    #[test]
    fn a_division_short_of_supply_loses_its_store_and_its_gain() {
        // A guess, not measured (docs/CANON.md, "Stored supply"): the loss is (1 - fraction) x grace / 24 an hour.
        let (supply, _rules, _world) = line();
        let store = StoredSupply { hours: f("100"), gain: f("0.15") };
        let after = supply.next_store(store, f("0"));
        assert_eq!((after.hours, after.gain), (f("97"), f("0")));
        let half = supply.next_store(store, f("0.5"));
        assert_eq!(half.hours, f("98.5"));
        let empty = supply.next_store(StoredSupply { hours: f("1"), gain: f("0") }, f("0"));
        assert_eq!(empty.hours, Fixed::ZERO, "never below zero");
    }

    #[test]
    fn the_array_version_gives_the_same_tables_as_the_reference() {
        let (mut supply, mut rules, world) = line();
        supply.state_infrastructure.insert(StateId(1), 3);
        supply.terrain_penalty.insert(ProvinceId(2), f("0.1"));
        supply.terrain_penalty.insert(ProvinceId(4), f("-0.2"));
        for (a, b) in [(1, 2), (2, 3)] {
            supply.rails.entry(ProvinceId(a)).or_default().push((ProvinceId(b), 3));
            supply.rails.entry(ProvinceId(b)).or_default().push((ProvinceId(a), 3));
        }
        for links in supply.rails.values_mut() {
            links.sort();
        }
        supply.dense = supply.build_dense(&rules.network, &rules.territory);
        let reference = supply.hub_supply(&world, &rules, tag("AAA"));
        assert!(reference.len() >= 4, "the capital's and the node's flows: {reference:?}");
        rules.supply = Some(supply);
        let tables = hub_tables(&world, &rules);
        assert_eq!(tables.get(&tag("AAA")), Some(&reference));
    }
    #[test]
    fn state_supply_adds_infrastructure_population_base_and_victory_points() {
        let (mut supply, mut rules, mut world) = line();
        supply.state_infrastructure.insert(StateId(1), 4);
        rules.territory.victory_points.insert(ProvinceId(2), f("10"));
        world
            .states
            .insert(StateId(1), crate::world::StateControl { owner: Some(tag("AAA")), controller: Some(tag("AAA")) });
        // 4 x 0.3 + 2 x 0.18 + 3 x 0.2 + (0.2 + 10 x 0.05) = 1.2 + 0.36 + 0.6 + 0.7
        assert_eq!(supply.state_supply(&world, &rules, StateId(1), tag("AAA")), f("2.86"));
        // An occupier uses the other population factor (1.2 + 0.4 + 0.6 + 0.7); the owner keeps nothing of the state itself, only the
        // victory province it still holds.
        world
            .states
            .insert(StateId(1), crate::world::StateControl { owner: Some(tag("BBB")), controller: Some(tag("AAA")) });
        assert_eq!(supply.state_supply(&world, &rules, StateId(1), tag("AAA")), f("2.9"));
        assert_eq!(supply.state_supply(&world, &rules, StateId(1), tag("BBB")), Fixed::ZERO);
    }
}
