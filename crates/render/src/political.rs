//! The political map: every land province in its owner's colour, with country, state and province borders.
//!
//! Painted on the CPU into an RGBA image of the province bitmap's size. This is the first, flat version of the map
//! (`docs/M6_MAP.md`, step 2); the look of the original (terrain under the colour, border textures, widths) comes in
//! later steps. Every colour that is not a country colour is a **placeholder** in [`PoliticalStyle`], not a
//! measured value.

use std::collections::{BTreeMap, HashMap};

use data::provinces::{ProvinceId, ProvinceKind};
use data::states::StateId;
use data::{Database, Tag};
use map::{NO_PROVINCE, ProvinceMap, Raster};
use sim::world::World;

use crate::colors::political_color;

/// What the political map knows about one province.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProvinceClass {
    /// Sea or lake (from `definition.csv`).
    Water { lake: bool },
    /// Land, with its state (if any state lists it) and the country whose colour it takes: the province's controller
    /// (oracle O9: the original fills an occupied province with the occupier's colour, no stripes), else its state's
    /// owner (if any).
    Land { state: Option<StateId>, owner: Option<Tag> },
}

/// Which border a pixel lies on, strongest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BorderKind {
    /// Between different owners, or between land and water.
    Country,
    /// Between two states of one owner.
    State,
    /// Between two provinces of one state.
    Province,
}

/// Classes of all provinces, and problems found while building them.
#[derive(Debug, Clone, Default)]
pub struct PoliticalLayout {
    pub classes: BTreeMap<ProvinceId, ProvinceClass>,
    /// Provinces listed by more than one state: `(province, state kept, state ignored)`. The first state by id is
    /// kept; what the original does is not measured.
    pub in_several_states: Vec<(ProvinceId, StateId, StateId)>,
    /// Land provinces no state lists.
    pub stateless_land: Vec<ProvinceId>,
}

impl PoliticalLayout {
    /// Classes from the province definitions, the states' province lists and the world's province controllers
    /// (state owners where a province has none).
    pub fn build(db: &Database, world: &World) -> PoliticalLayout {
        let mut out = PoliticalLayout::default();
        let mut state_of: BTreeMap<ProvinceId, StateId> = BTreeMap::new();
        for (state_id, def) in &db.states.by_id {
            for province in &def.provinces {
                match state_of.get(province) {
                    Some(kept) => out.in_several_states.push((*province, *kept, *state_id)),
                    None => {
                        state_of.insert(*province, *state_id);
                    }
                }
            }
        }
        for (id, def) in &db.provinces.by_id {
            let class = match def.kind {
                ProvinceKind::Sea => ProvinceClass::Water { lake: false },
                ProvinceKind::Lake => ProvinceClass::Water { lake: true },
                ProvinceKind::Land => {
                    let state = state_of.get(id).copied();
                    if state.is_none() {
                        out.stateless_land.push(*id);
                    }
                    let owner = world
                        .province_control
                        .get(id)
                        .copied()
                        .or_else(|| state.and_then(|s| world.states.get(&s)).and_then(|c| c.owner));
                    ProvinceClass::Land { state, owner }
                }
            };
            out.classes.insert(*id, class);
        }
        out
    }

    /// The border between two provinces with these classes, or `None` if none is drawn (same province, or water
    /// against water).
    pub fn border(a: ProvinceClass, b: ProvinceClass) -> Option<BorderKind> {
        use ProvinceClass::{Land, Water};
        match (a, b) {
            (Water { .. }, Water { .. }) => None,
            (Water { .. }, Land { .. }) | (Land { .. }, Water { .. }) => Some(BorderKind::Country),
            (Land { owner: oa, state: sa }, Land { owner: ob, state: sb }) => Some(if oa != ob {
                BorderKind::Country
            } else if sa != sb {
                BorderKind::State
            } else {
                BorderKind::Province
            }),
        }
    }
}

/// Placeholder colours of the flat political map. None of them is measured from the original yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticalStyle {
    pub sea: [u8; 3],
    pub lake: [u8; 3],
    /// Land without an owner, and pixels of an unknown colour.
    pub unowned: [u8; 3],
    /// An owner with no colour in the files.
    pub uncoloured_owner: [u8; 3],
    pub country_border: [u8; 3],
    /// Fill colour × `state_border_shade / 256` on state borders.
    pub state_border_shade: u16,
    /// Fill colour × `province_border_shade / 256` on province borders.
    pub province_border_shade: u16,
}

impl Default for PoliticalStyle {
    fn default() -> Self {
        PoliticalStyle {
            sea: [38, 60, 92],
            lake: [52, 84, 120],
            unowned: [128, 128, 128],
            uncoloured_owner: [255, 0, 255],
            country_border: [20, 20, 20],
            state_border_shade: 160,
            province_border_shade: 224,
        }
    }
}

fn shade(c: [u8; 3], factor: u16) -> [u8; 3] {
    c.map(|v| ((u32::from(v) * u32::from(factor)) / 256).min(255) as u8)
}

/// Paints the political map: one RGBA pixel per pixel of the province map (alpha always 255).
///
/// A pixel is drawn as a border when its right or lower neighbour belongs to a province with a border between
/// them ([`PoliticalLayout::border`]), so each border is one pixel wide. The strongest kind wins. The map wraps
/// east-west (oracle M1, `docs/CANON.md`), so the right neighbour of the last column is the first column.
pub fn paint(map: &ProvinceMap, layout: &PoliticalLayout, db: &Database, style: &PoliticalStyle) -> Raster<[u8; 4]> {
    // Dense per-province lookups (read-only; never iterated).
    let mut fill: HashMap<u32, [u8; 3]> = HashMap::new();
    let mut class: HashMap<u32, ProvinceClass> = HashMap::new();
    for (id, c) in &layout.classes {
        let colour = match c {
            ProvinceClass::Water { lake: false } => style.sea,
            ProvinceClass::Water { lake: true } => style.lake,
            ProvinceClass::Land { owner: None, .. } => style.unowned,
            ProvinceClass::Land { owner: Some(tag), .. } => {
                db.countries.get(*tag).and_then(political_color).unwrap_or(style.uncoloured_owner)
            }
        };
        fill.insert(id.0, colour);
        class.insert(id.0, *c);
    }

    let ids = map.ids();
    let border_between = |p: u32, q: u32| -> Option<BorderKind> {
        if p == q || p == NO_PROVINCE || q == NO_PROVINCE {
            return None;
        }
        PoliticalLayout::border(*class.get(&p)?, *class.get(&q)?)
    };

    let width = ids.width();
    Raster::from_fn(width, ids.height(), |x, y| {
        let id = ids.get(x, y).copied().unwrap_or(NO_PROVINCE);
        let base = fill.get(&id).copied().unwrap_or(style.unowned);
        let x_right = if x + 1 >= width { 0 } else { x + 1 };
        let right = ids.get(x_right, y).and_then(|&q| border_between(id, q));
        let down = y.checked_add(1).and_then(|y1| ids.get(x, y1)).and_then(|&q| border_between(id, q));
        let rgb = match right.into_iter().chain(down).min() {
            Some(BorderKind::Country) => style.country_border,
            Some(BorderKind::State) => shade(base, style.state_border_shade),
            Some(BorderKind::Province) => shade(base, style.province_border_shade),
            None => base,
        };
        [rgb[0], rgb[1], rgb[2], 255]
    })
}
