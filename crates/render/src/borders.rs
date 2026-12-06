//! Border lines between provinces, as the original draws them over the map (`docs/M6_MAP.md`, step 6).
//!
//! Facts (`docs/CANON.md`, "Border lines"):
//!
//! - The original draws each border as a strip of `NDefines.NGraphics.BORDER_WIDTH` world units (= map pixels)
//!   textured across its width with `map/terrain/border_<kind>_0.dds` and blended by the texture's alpha
//!   (`gfx/FX/border.shader`, read for facts only). The kinds with a texture: country, state, province, sea,
//!   sea region, impassable.
//! - Province and state borders fade out with the camera between `PROVINCE_BORDER_FADE_NEAR/FAR` and
//!   `STATE_BORDER_FADE_NEAR/FAR` (`common/defines/00_graphics.lua`).
//! - A border can carry a highlight colour (`border.shader`): added to the texture's colour, strongest in the middle
//!   of the strip, pulsing with `sin(2.5 × time)`. Demilitarised states are outlined in
//!   `BORDER_COLOR_DEMILITARIZED_*` (oracle M1: red around the Rhineland and Danzig, on land borders only).
//!
//! Ours (own design and guesses, recorded in `CANON.md`):
//!
//! - A border runs along the pixel edges between two provinces of `provinces.bmp`. Edges are joined into chains that
//!   end where three or more borders meet or where the pair of provinces changes; a chain's points are the corner it
//!   starts at, the middles of its pixel edges and the corner it ends at, smoothed [`SMOOTHING_PASSES`] times with
//!   the ends kept in place, so that lines meet at their junctions. The original's lines are smooth (oracle M1); how
//!   it smooths them is not known.
//! - Which pairs get which line ([`LineKind::between`], [`BorderRules`]): land against land by owner, state and
//!   province; sea against sea by strategic region; coasts and lakes get none (none is seen on the oracle M1
//!   screenshots). **Guesses**, not compared with the original: impassable borders (`adjacencies.csv` type
//!   `impassable`, and the outline of states with `impassable = yes`) take the impassable texture; a demilitarised
//!   state's land borders with other states take the highlight.
//! - The window draws the lines with the GPU from a grid of segments ([`SegmentGrid`]) and the textures' profiles
//!   across the line ([`BorderProfile`]), box-filtered over the screen pixel so that a line narrower than a pixel
//!   stays continuous and faint, as the original's sea lines do with the camera far away. Every kind is laid over
//!   the map in linear light (measured: oracle M3 for the demilitarised highlight, oracle M4 for the plain lines).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use data::Database;
use data::adjacencies::AdjacencyKind;
use data::defines::Defines;
use data::provinces::ProvinceId;
use data::states::StateId;
use data::strategic_regions::RegionId;
use map::{NO_PROVINCE, ProvinceMap};
use vfs::Vfs;

use crate::political::{PoliticalLayout, ProvinceClass};

/// How many times a chain's points are smoothed (each pass moves every inner point to `(prev + 2 × self + next) / 4`).
/// Our choice: enough to take the stair steps out of the pixel edges without moving a line by more than a fraction
/// of a pixel.
pub const SMOOTHING_PASSES: usize = 3;

/// Size in map pixels of a cell of [`SegmentGrid`].
pub const GRID_CELL: u32 = 8;

/// Samples of a [`BorderProfile`] across the line (its cumulative table has one more).
pub const PROFILE_SAMPLES: usize = 256;

const DEFINES_SECTION: &str = "NDefines.NGraphics";

/// The kinds of line drawn, in the order they are drawn (later ones on top).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LineKind {
    /// Between two provinces of one state.
    Province,
    /// Between two states of one owner.
    State,
    /// Between two sea provinces of one strategic region.
    Sea,
    /// Between land of different owners (an owner may be none).
    Country,
    /// An impassable border (**guess**, see the module notes).
    Impassable,
    /// Between two sea provinces of different strategic regions.
    SeaRegion,
    /// A state border of a demilitarised state: the state line with the demilitarised highlight.
    DemilitarizedState,
    /// A country border of a demilitarised state: the country line with the demilitarised highlight.
    DemilitarizedCountry,
}

impl LineKind {
    /// Every kind, in drawing order. At most 8 (the GPU keeps the kind in 3 bits).
    pub const ALL: [LineKind; 8] = [
        LineKind::Province,
        LineKind::State,
        LineKind::Sea,
        LineKind::Country,
        LineKind::Impassable,
        LineKind::SeaRegion,
        LineKind::DemilitarizedState,
        LineKind::DemilitarizedCountry,
    ];

    /// Index in [`LineKind::ALL`] (also the number the GPU uses).
    pub fn index(self) -> u32 {
        self as u32
    }

    /// The texture drawn across the line (detail level 0).
    pub fn texture_path(self) -> &'static str {
        match self {
            LineKind::Province => "map/terrain/border_province_0.dds",
            LineKind::State | LineKind::DemilitarizedState => "map/terrain/border_state_0.dds",
            LineKind::Sea => "map/terrain/border_sea_0.dds",
            LineKind::Country | LineKind::DemilitarizedCountry => "map/terrain/border_country_0.dds",
            LineKind::Impassable => "map/terrain/border_impassable_0.dds",
            LineKind::SeaRegion => "map/terrain/border_sea_region_0.dds",
        }
    }

    /// Whether the demilitarised highlight is laid over the texture.
    pub fn demilitarized(self) -> bool {
        matches!(self, LineKind::DemilitarizedState | LineKind::DemilitarizedCountry)
    }

    /// The line between two provinces with these classes and strategic regions, or `None` (same province, a coast,
    /// a lake).
    pub fn between(
        a: ProvinceClass,
        b: ProvinceClass,
        region_a: Option<RegionId>,
        region_b: Option<RegionId>,
    ) -> Option<LineKind> {
        use ProvinceClass::{Land, Water};
        match (a, b) {
            (Land { owner: oa, state: sa }, Land { owner: ob, state: sb }) => Some(if oa != ob {
                LineKind::Country
            } else if sa != sb {
                LineKind::State
            } else {
                LineKind::Province
            }),
            (Water { lake: false }, Water { lake: false }) => {
                Some(if region_a != region_b { LineKind::SeaRegion } else { LineKind::Sea })
            }
            _ => None,
        }
    }
}

/// One border line: points in map pixels (x east, y south; corners of pixels at whole numbers). x is not wrapped: a
/// line crossing the east-west seam continues past the map width or below 0.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub kind: LineKind,
    pub points: Vec<[f32; 2]>,
    /// The line is a loop (its last point joins its first).
    pub closed: bool,
}

impl Line {
    /// The line's segments, including the closing one of a loop.
    pub fn segments(&self) -> impl Iterator<Item = ([f32; 2], [f32; 2])> + '_ {
        let n = self.points.len();
        let count = if self.closed && n > 2 { n } else { n.saturating_sub(1) };
        (0..count).map(move |i| (self.points[i], self.points[(i + 1) % n]))
    }
}

/// What the files say about borders besides owners and states.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BorderRules {
    /// Strategic region of every province that has one.
    pub regions: BTreeMap<ProvinceId, RegionId>,
    /// States demilitarised at the start (`set_demilitarized_zone = yes` in their plain history).
    pub demilitarized: BTreeSet<StateId>,
    /// States with `impassable = yes`.
    pub impassable_states: BTreeSet<StateId>,
    /// Province pairs of `adjacencies.csv` lines of type `impassable`, smaller id first.
    pub impassable_pairs: BTreeSet<(ProvinceId, ProvinceId)>,
}

impl BorderRules {
    pub fn from_database(db: &Database) -> BorderRules {
        let mut rules = BorderRules::default();
        for (id, region) in &db.strategic_regions.by_id {
            for p in &region.provinces {
                rules.regions.entry(*p).or_insert(*id);
            }
        }
        for (id, state) in &db.states.by_id {
            if state.history.demilitarized {
                rules.demilitarized.insert(*id);
            }
            if state.impassable {
                rules.impassable_states.insert(*id);
            }
        }
        for adjacency in &db.adjacencies.list {
            if adjacency.kind == AdjacencyKind::Impassable {
                let (a, b) = (adjacency.from.min(adjacency.to), adjacency.from.max(adjacency.to));
                rules.impassable_pairs.insert((a, b));
            }
        }
        rules
    }
}

/// What decides the line between two pixels: dense per-province lookups (read only, never iterated).
struct Classes {
    class: HashMap<u32, ProvinceClass>,
    region: HashMap<u32, RegionId>,
    demilitarized: HashSet<StateId>,
    impassable_states: HashSet<StateId>,
    impassable_pairs: HashSet<(u32, u32)>,
}

impl Classes {
    fn new(layout: &PoliticalLayout, rules: &BorderRules) -> Classes {
        Classes {
            class: layout.classes.iter().map(|(id, c)| (id.0, *c)).collect(),
            region: rules.regions.iter().map(|(id, r)| (id.0, *r)).collect(),
            demilitarized: rules.demilitarized.iter().copied().collect(),
            impassable_states: rules.impassable_states.iter().copied().collect(),
            impassable_pairs: rules.impassable_pairs.iter().map(|(a, b)| (a.0, b.0)).collect(),
        }
    }

    fn kind(&self, a: u32, b: u32) -> Option<LineKind> {
        if a == b || a == NO_PROVINCE || b == NO_PROVINCE {
            return None;
        }
        let (ca, cb) = (*self.class.get(&a)?, *self.class.get(&b)?);
        let base = LineKind::between(ca, cb, self.region.get(&a).copied(), self.region.get(&b).copied())?;
        let (ProvinceClass::Land { state: sa, .. }, ProvinceClass::Land { state: sb, .. }) = (ca, cb) else {
            return Some(base);
        };
        let impassable = |s: Option<StateId>| s.is_some_and(|s| self.impassable_states.contains(&s));
        if self.impassable_pairs.contains(&(a.min(b), a.max(b))) || impassable(sa) != impassable(sb) {
            return Some(LineKind::Impassable);
        }
        let demilitarized = |s: Option<StateId>| s.is_some_and(|s| self.demilitarized.contains(&s));
        if sa != sb && (demilitarized(sa) || demilitarized(sb)) {
            return Some(if base == LineKind::Country {
                LineKind::DemilitarizedCountry
            } else {
                LineKind::DemilitarizedState
            });
        }
        Some(base)
    }
}

/// The pixel-edge graph: for every edge between two pixels, the line kind drawn on it (0 = none, k = kind k − 1).
///
/// Corners are `(x, y)` with `x` in `0..w` (the corner at `x = w` is the one at `x = 0`: the map wraps east-west) and
/// `y` in `0..=h`. Horizontal edge `(x, y)` runs from corner `(x, y)` to `(x + 1, y)` between pixels `(x, y − 1)` and
/// `(x, y)`; vertical edge `(x, y)` runs from corner `(x, y)` to `(x, y + 1)` between pixels `(x − 1, y)` and `(x, y)`.
struct EdgeGraph<'a> {
    w: usize,
    h: usize,
    ids: &'a [u32],
    horizontal: Vec<u8>,
    vertical: Vec<u8>,
}

/// An edge of [`EdgeGraph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    H(usize, usize),
    V(usize, usize),
}

impl<'a> EdgeGraph<'a> {
    fn build(map: &'a ProvinceMap, classes: &Classes) -> EdgeGraph<'a> {
        let (w, h) = (map.width() as usize, map.height() as usize);
        let ids = map.ids().as_slice();
        let code = |k: Option<LineKind>| k.map_or(0, |k| k as u8 + 1);
        let mut horizontal = vec![0u8; w * (h + 1)];
        let mut vertical = vec![0u8; w * h];
        if ids.len() == w * h {
            for y in 1..h {
                for x in 0..w {
                    horizontal[y * w + x] = code(classes.kind(ids[(y - 1) * w + x], ids[y * w + x]));
                }
            }
            for y in 0..h {
                for x in 0..w {
                    vertical[y * w + x] = code(classes.kind(ids[y * w + (x + w - 1) % w], ids[y * w + x]));
                }
            }
        }
        EdgeGraph { w, h, ids, horizontal, vertical }
    }

    fn code(&self, e: Edge) -> u8 {
        match e {
            Edge::H(x, y) => self.horizontal[y * self.w + x],
            Edge::V(x, y) => self.vertical[y * self.w + x],
        }
    }

    fn slot(&self, e: Edge) -> usize {
        match e {
            Edge::H(x, y) => y * self.w + x,
            Edge::V(x, y) => self.w * (self.h + 1) + y * self.w + x,
        }
    }

    /// The two provinces on either side, smaller first.
    fn pair(&self, e: Edge) -> (u32, u32) {
        let w = self.w;
        let (p, q) = match e {
            Edge::H(x, y) => (self.ids[(y - 1) * w + x], self.ids[y * w + x]),
            Edge::V(x, y) => (self.ids[y * w + (x + w - 1) % w], self.ids[y * w + x]),
        };
        (p.min(q), p.max(q))
    }

    /// Edges with a line at corner `(x, y)`, in a fixed order (east, south, west, north), with the step in x and y
    /// that leads along each to its other corner.
    fn incident(&self, x: usize, y: usize) -> impl Iterator<Item = (Edge, i32, i32)> + '_ {
        let w = self.w;
        let east = (y > 0 && y < self.h).then_some((Edge::H(x, y), 1, 0));
        let south = (y < self.h).then_some((Edge::V(x, y), 0, 1));
        let west = (y > 0 && y < self.h).then_some((Edge::H((x + w - 1) % w, y), -1, 0));
        // Lazy: `y - 1` must not be evaluated on the top row.
        let north = (y > 0).then(|| (Edge::V(x, y - 1), 0, -1));
        [east, south, west, north].into_iter().flatten().filter(|(e, _, _)| self.code(*e) != 0)
    }

    /// A corner where a chain must end: not exactly two edges, or two edges between different pairs of provinces.
    fn is_node(&self, x: usize, y: usize) -> bool {
        let mut it = self.incident(x, y);
        match (it.next(), it.next(), it.next()) {
            (Some((a, _, _)), Some((b, _, _)), None) => self.pair(a) != self.pair(b),
            _ => true,
        }
    }
}

/// All border lines of the map, smoothed, in a deterministic order (chains starting at junctions, by corner, then
/// loops, by edge).
pub fn lines(map: &ProvinceMap, layout: &PoliticalLayout, rules: &BorderRules) -> Vec<Line> {
    let classes = Classes::new(layout, rules);
    let graph = EdgeGraph::build(map, &classes);
    let (w, h) = (graph.w, graph.h);
    let mut visited = vec![false; w * (h + 1) + w * h];
    let mut out = Vec::new();
    if w == 0 || h == 0 {
        return out;
    }

    // Open chains, from every junction or end.
    for y in 0..=h {
        for x in 0..w {
            if graph.incident(x, y).next().is_none() || !graph.is_node(x, y) {
                continue;
            }
            let starts: Vec<(Edge, i32, i32)> = graph.incident(x, y).collect();
            for (edge, dx, dy) in starts {
                if !visited[graph.slot(edge)] {
                    out.push(walk(&graph, &mut visited, (x, y), (edge, dx, dy), false));
                }
            }
        }
    }
    // Loops: every edge left belongs to a chain without a junction.
    for y in 0..=h {
        for x in 0..w {
            for (edge, dx, dy) in graph.incident(x, y).collect::<Vec<_>>() {
                if !visited[graph.slot(edge)] {
                    out.push(walk(&graph, &mut visited, (x, y), (edge, dx, dy), true));
                }
            }
        }
    }
    for line in &mut out {
        smooth(&mut line.points, line.closed, SMOOTHING_PASSES);
    }
    out
}

/// Follows a chain from corner `start` along `first` until a node (or, for a loop, back to the start).
fn walk(
    graph: &EdgeGraph<'_>,
    visited: &mut [bool],
    start: (usize, usize),
    first: (Edge, i32, i32),
    closed: bool,
) -> Line {
    let w = graph.w as i64;
    let kind = LineKind::ALL[usize::from(graph.code(first.0) - 1)];
    let mut points = Vec::new();
    if !closed {
        points.push([start.0 as f32, start.1 as f32]);
    }
    // Unwrapped corner position, so that a chain across the seam stays continuous.
    let (mut ux, mut uy) = (start.0 as i64, start.1 as i64);
    let (mut edge, mut dx, mut dy) = first;
    loop {
        visited[graph.slot(edge)] = true;
        points.push([ux as f32 + dx as f32 * 0.5, uy as f32 + dy as f32 * 0.5]);
        ux += i64::from(dx);
        uy += i64::from(dy);
        let (cx, cy) = (ux.rem_euclid(w) as usize, uy as usize);
        if !closed && graph.is_node(cx, cy) {
            points.push([ux as f32, uy as f32]);
            break;
        }
        // Not a node: exactly one other edge goes on.
        let next = graph.incident(cx, cy).find(|(e, _, _)| *e != edge);
        match next {
            Some(n) if !visited[graph.slot(n.0)] => (edge, dx, dy) = n,
            _ => break,
        }
    }
    Line { kind, points, closed }
}

/// Moves every point (except the ends of an open line) to `(prev + 2 × self + next) / 4`, `passes` times.
pub fn smooth(points: &mut [[f32; 2]], closed: bool, passes: usize) {
    let n = points.len();
    if n < 3 {
        return;
    }
    let mut next = points.to_vec();
    for _ in 0..passes {
        for i in 0..n {
            let (prev, after) = if closed {
                ((i + n - 1) % n, (i + 1) % n)
            } else if i == 0 || i == n - 1 {
                next[i] = points[i];
                continue;
            } else {
                (i - 1, i + 1)
            };
            for c in 0..2 {
                next[i][c] = (points[prev][c] + 2.0 * points[i][c] + points[after][c]) * 0.25;
            }
        }
        points.copy_from_slice(&next);
    }
}

/// The lines cut into segments and sorted into square cells of [`GRID_CELL`] map pixels, for the GPU: a pixel looks
/// only at the segments of the cells around it.
#[derive(Debug, Clone, PartialEq)]
pub struct SegmentGrid {
    /// Cell size in map pixels.
    pub cell: u32,
    pub columns: u32,
    pub rows: u32,
    /// Ends of each segment: `[ax, ay, bx, by]` in map pixels (x unwrapped, see [`Line`]).
    pub segments: Vec<[f32; 4]>,
    /// Per cell (row by row), where its entries start in `entries`; one more at the end.
    pub offsets: Vec<u32>,
    /// Per cell, its segments: `segment index × 8 + line kind index`.
    pub entries: Vec<u32>,
}

impl SegmentGrid {
    /// A grid for a map of `size` pixels. Each segment goes into every cell its bounding box touches (x wrapped).
    pub fn build(lines: &[Line], size: (u32, u32)) -> SegmentGrid {
        let cell = GRID_CELL;
        let (w, h) = (size.0.max(1), size.1.max(1));
        let (columns, rows) = (w.div_ceil(cell), h.div_ceil(cell));
        let mut segments = Vec::new();
        let mut per_cell: Vec<Vec<u32>> = vec![Vec::new(); (columns * rows) as usize];
        let mut cells = Vec::new();
        for line in lines {
            for (a, b) in line.segments() {
                let Ok(index) = u32::try_from(segments.len()) else { break };
                if index >= u32::MAX / 8 {
                    break;
                }
                segments.push([a[0], a[1], b[0], b[1]]);
                cells.clear();
                let (x0, x1) = (a[0].min(b[0]).floor() as i64, a[0].max(b[0]).floor() as i64);
                let (y0, y1) = (a[1].min(b[1]).floor() as i64, a[1].max(b[1]).floor() as i64);
                for y in y0..=y1 {
                    let row = (y.clamp(0, i64::from(h) - 1) as u32) / cell;
                    for x in x0..=x1 {
                        let column = (x.rem_euclid(i64::from(w)) as u32) / cell;
                        let c = row * columns + column;
                        if !cells.contains(&c) {
                            cells.push(c);
                        }
                    }
                }
                for &c in &cells {
                    per_cell[c as usize].push(index * 8 + line.kind.index());
                }
            }
        }
        let mut offsets = Vec::with_capacity(per_cell.len() + 1);
        let mut entries = Vec::new();
        for list in per_cell {
            offsets.push(u32::try_from(entries.len()).unwrap_or(u32::MAX));
            entries.extend(list);
        }
        offsets.push(u32::try_from(entries.len()).unwrap_or(u32::MAX));
        SegmentGrid { cell, columns, rows, segments, offsets, entries }
    }
}

/// A border texture reduced to its profile across the line: per sample, the mean over the texture's length of colour
/// (in linear light) × alpha (r, g, b, 0..1) and alpha. The shipped border textures are (nearly) constant along their length, so the
/// profile keeps what they show; the small variation along `border_sea_region` is lost.
#[derive(Debug, Clone, PartialEq)]
pub struct BorderProfile {
    /// [`PROFILE_SAMPLES`] samples from one side of the strip (texture row 0) to the other.
    pub samples: Vec<[f32; 4]>,
}

impl BorderProfile {
    /// The profile of a decoded texture (rows across the line, columns along it), resampled to [`PROFILE_SAMPLES`].
    pub fn from_image(image: &dds::Image) -> BorderProfile {
        BorderProfile::highlighted(image, None, 0.0)
    }

    /// The profile of a texture with a highlight colour (RGBA, 0..1) laid over every texel as the original does
    /// ([`highlight_texel`]) at pulse `pulse` (the sine, −1..1); `None` gives the plain profile.
    ///
    /// Every profile is in **linear light**: the texels are decoded from sRGB (before the highlight is added), and
    /// the window lays the profile over the map in linear light (`docs/CANON.md`, "Border lines": oracle M3 matched
    /// the original's demilitarised red this way, oracle M4 its plain lines; blended as stored values both are far
    /// too dark).
    pub fn highlighted(image: &dds::Image, highlight: Option<[f32; 4]>, pulse: f64) -> BorderProfile {
        let (w, h) = (image.width.max(1) as usize, image.height as usize);
        let mut rows = Vec::with_capacity(h);
        for y in 0..h {
            // Position across the strip of this row's centre, 0..1.
            let across = (y as f64 + 0.5) / h as f64;
            let mut sum = [0f64; 4];
            for x in 0..w {
                let p = image.pixels.get(y * w + x).copied().unwrap_or([0; 4]);
                let [tr, tg, tb, ta] = p.map(|v| f64::from(v) / 255.0);
                let linear = [srgb_to_linear(tr), srgb_to_linear(tg), srgb_to_linear(tb), ta];
                let [r, g, b, a] = match highlight {
                    Some(colour) => highlight_texel(linear, colour.map(f64::from), across, pulse),
                    None => linear,
                };
                for (c, v) in [r, g, b].into_iter().enumerate() {
                    sum[c] += v * a;
                }
                sum[3] += a;
            }
            rows.push(sum.map(|s| (s / w as f64) as f32));
        }
        let samples =
            (0..PROFILE_SAMPLES).map(|i| if h == 0 { [0.0; 4] } else { rows[i * h / PROFILE_SAMPLES] }).collect();
        BorderProfile { samples }
    }

    /// Running sums of the samples divided by their count: entry `i` is the integral of the profile from 0 to
    /// `i / PROFILE_SAMPLES` of the width ([`PROFILE_SAMPLES`] + 1 entries). The GPU takes differences of it to
    /// average the profile over a screen pixel.
    pub fn cumulative(&self) -> Vec<[f32; 4]> {
        let n = self.samples.len().max(1) as f64;
        let mut sum = [0f64; 4];
        let mut out = Vec::with_capacity(self.samples.len() + 1);
        out.push([0.0; 4]);
        for s in &self.samples {
            for c in 0..4 {
                sum[c] += f64::from(s[c]) / n;
            }
            out.push(sum.map(|v| v as f32));
        }
        out
    }
}

/// Highlight strength: `smoothstep(0, 1, PULSE_REACH − |across − 0.5| + PULSE_AMPLITUDE × sin(PULSE_RATE × time))`
/// times the highlight's alpha (`gfx/FX/border.shader`, numbers read for facts only).
pub const PULSE_REACH: f64 = 0.8;
/// How far the pulse moves the highlight's reach (`border.shader`).
pub const PULSE_AMPLITUDE: f64 = 0.15;
/// The pulse's rate in radians per second (`border.shader` gives 2.5 per unit of its time; oracle M3 timed the
/// original's pulse at 2.50 per second, a period of 2.51 s).
pub const PULSE_RATE: f64 = 2.5;
/// Values of the pulse's sine, evenly spaced from −1 to 1, at which the highlighted profiles are prepared for the GPU
/// ([`load_pulse_profiles`]); the window blends the two nearest. Our choice: fine enough that the blend is not seen.
pub const PULSE_STEPS: usize = 17;

/// The sRGB decoding curve (stored value 0..1 to linear light 0..1).
pub fn srgb_to_linear(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// The pulse's sine at `seconds` (the shader's time is in seconds: oracle M3 measured 2.50 rad/s).
pub fn pulse_sine(seconds: f64) -> f64 {
    if seconds.is_finite() { (PULSE_RATE * seconds).sin() } else { 0.0 }
}

/// The pulse's sine at step `step` of [`PULSE_STEPS`].
pub fn pulse_step_sine(step: usize) -> f64 {
    -1.0 + 2.0 * step.min(PULSE_STEPS - 1) as f64 / (PULSE_STEPS - 1) as f64
}

/// Where the sine `sine` falls among the [`PULSE_STEPS`] steps: 0 at −1, `PULSE_STEPS − 1` at 1.
pub fn pulse_step_position(sine: f64) -> f64 {
    let s = if sine.is_finite() { sine.clamp(-1.0, 1.0) } else { 0.0 };
    (s + 1.0) * 0.5 * (PULSE_STEPS - 1) as f64
}
/// How much of the texel's alpha holds the highlight back from its colour (`border.shader`).
pub const HIGHLIGHT_ALPHA_SHARE: f64 = 0.35;
/// The highlight's own opacity is its strength less this (`border.shader`).
pub const HIGHLIGHT_OPACITY_OFFSET: f64 = 0.2;

/// A texel (RGBA, 0..1) of a border texture at position `across` (0..1) across the strip, with `highlight` (RGBA)
/// laid over it at pulse `pulse` (the sine, −1..1): the highlight colour is added where its strength exceeds the
/// texel's alpha share, and the texel becomes at least as opaque as the strength less the offset (all clamped to
/// 0..1).
pub fn highlight_texel(texel: [f64; 4], highlight: [f64; 4], across: f64, pulse: f64) -> [f64; 4] {
    let x = (PULSE_REACH - (across - 0.5).abs() + PULSE_AMPLITUDE * pulse.clamp(-1.0, 1.0)).clamp(0.0, 1.0);
    let strength = (x * x * (3.0 - 2.0 * x)) * highlight[3].clamp(0.0, 1.0);
    let add = (strength - texel[3] * HIGHLIGHT_ALPHA_SHARE).clamp(0.0, 1.0);
    let colour = |c: usize| (texel[c] + highlight[c] * add).clamp(0.0, 1.0);
    [colour(0), colour(1), colour(2), texel[3].max(strength - HIGHLIGHT_OPACITY_OFFSET).clamp(0.0, 1.0)]
}

#[derive(Debug)]
pub enum BorderError {
    Vfs(vfs::VfsError),
    Dds {
        path: String,
        error: dds::DdsError,
    },
    /// A define is missing or not a number.
    Define(String),
}

impl fmt::Display for BorderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BorderError::Vfs(e) => write!(f, "{e}"),
            BorderError::Dds { path, error } => write!(f, "{path}: {error}"),
            BorderError::Define(key) => write!(f, "{DEFINES_SECTION}.{key} is missing or not a number"),
        }
    }
}

impl std::error::Error for BorderError {}

/// The texture drawn across lines of `kind`, detail level 0.
fn load_texture(vfs: &Vfs, kind: LineKind) -> Result<dds::Image, BorderError> {
    let path = kind.texture_path();
    let bytes = vfs.read(path).map_err(BorderError::Vfs)?;
    dds::Dds::parse(&bytes)
        .and_then(|d| d.decode(0))
        .map_err(|error| BorderError::Dds { path: path.to_string(), error })
}

/// The profiles of all line kinds, in the order of [`LineKind::ALL`], with the highlights of `style` at the pulse's
/// mean (the sine at 0).
pub fn load_profiles(vfs: &Vfs, style: &BorderStyle) -> Result<Vec<BorderProfile>, BorderError> {
    LineKind::ALL
        .iter()
        .map(|&kind| {
            let image = load_texture(vfs, kind)?;
            let highlight = kind.demilitarized().then_some(style.demilitarized);
            Ok(BorderProfile::highlighted(&image, highlight, 0.0))
        })
        .collect()
}

/// The profiles of the highlighted line kinds (those of [`LineKind::ALL`] with [`LineKind::demilitarized`], in that
/// order) at every pulse step: [`PULSE_STEPS`] profiles per kind, from the sine at −1 to 1 ([`pulse_step_sine`]).
pub fn load_pulse_profiles(vfs: &Vfs, style: &BorderStyle) -> Result<Vec<BorderProfile>, BorderError> {
    let mut out = Vec::new();
    for kind in LineKind::ALL.into_iter().filter(|k| k.demilitarized()) {
        let image = load_texture(vfs, kind)?;
        out.extend(
            (0..PULSE_STEPS)
                .map(|step| BorderProfile::highlighted(&image, Some(style.demilitarized), pulse_step_sine(step))),
        );
    }
    Ok(out)
}

/// Width of the lines and the camera heights at which province and state lines fade out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BorderStyle {
    /// `BORDER_WIDTH`, map pixels.
    pub width: f32,
    /// `PROVINCE_BORDER_FADE_NEAR`, `_FAR`.
    pub province_fade: (f32, f32),
    /// `STATE_BORDER_FADE_NEAR`, `_FAR`.
    pub state_fade: (f32, f32),
    /// `BORDER_COLOR_DEMILITARIZED_R`, `_G`, `_B`, `_A`.
    pub demilitarized: [f32; 4],
}

impl BorderStyle {
    pub fn from_defines(defines: &Defines) -> Result<BorderStyle, BorderError> {
        let number = |key: &str| -> Result<f32, BorderError> {
            let value = defines
                .number(&format!("{DEFINES_SECTION}.{key}"))
                .ok_or_else(|| BorderError::Define(key.to_string()))?;
            Ok((value.raw() as f64 / common::Fixed::SCALE as f64) as f32)
        };
        Ok(BorderStyle {
            width: number("BORDER_WIDTH")?,
            province_fade: (number("PROVINCE_BORDER_FADE_NEAR")?, number("PROVINCE_BORDER_FADE_FAR")?),
            state_fade: (number("STATE_BORDER_FADE_NEAR")?, number("STATE_BORDER_FADE_FAR")?),
            demilitarized: [
                number("BORDER_COLOR_DEMILITARIZED_R")?,
                number("BORDER_COLOR_DEMILITARIZED_G")?,
                number("BORDER_COLOR_DEMILITARIZED_B")?,
                number("BORDER_COLOR_DEMILITARIZED_A")?,
            ],
        })
    }

    /// Opacity of province and of state lines at border-fade height `height` ([`fade`]).
    pub fn opacities(&self, height: f32) -> (f32, f32) {
        (fade(height, self.province_fade), fade(height, self.state_fade))
    }
}

/// 1 up to `near`, 0 from `far` on, linear in between. **Guess:** linear (the files give only the two heights).
pub fn fade(height: f32, (near, far): (f32, f32)) -> f32 {
    if !height.is_finite() {
        return if height < 0.0 { 1.0 } else { 0.0 };
    }
    if far <= near {
        return if height < far { 1.0 } else { 0.0 };
    }
    (1.0 - (height - near) / (far - near)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothing_keeps_the_ends_and_straightens_steps() {
        let mut points = vec![[0.0, 0.0], [0.5, 0.0], [1.0, 0.5], [1.5, 1.0], [2.0, 1.0]];
        smooth(&mut points, false, 1);
        assert_eq!(points[0], [0.0, 0.0]);
        assert_eq!(points[4], [2.0, 1.0]);
        assert_eq!(points[2], [1.0, 0.5], "the middle of a symmetric step stays");
        assert_eq!(points[1], [0.5, 0.125]);
        let mut short = vec![[0.0, 0.0], [1.0, 1.0]];
        smooth(&mut short, false, 3);
        assert_eq!(short, vec![[0.0, 0.0], [1.0, 1.0]]);
        // A loop has no fixed ends: a square shrinks towards its centre but stays centred.
        let mut square = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        smooth(&mut square, true, 1);
        assert_eq!(square, vec![[0.25, 0.25], [0.75, 0.25], [0.75, 0.75], [0.25, 0.75]]);
    }

    #[test]
    fn fade_is_linear_between_near_and_far() {
        assert_eq!(fade(100.0, (200.0, 300.0)), 1.0);
        assert_eq!(fade(250.0, (200.0, 300.0)), 0.5);
        assert_eq!(fade(300.0, (200.0, 300.0)), 0.0);
        assert_eq!(fade(f32::INFINITY, (200.0, 300.0)), 0.0);
        assert_eq!(fade(f32::NAN, (200.0, 300.0)), 0.0);
        assert_eq!(fade(299.0, (300.0, 300.0)), 1.0);
        let style = BorderStyle {
            width: 1.5,
            province_fade: (200.0, 300.0),
            state_fade: (400.0, 500.0),
            demilitarized: [1.0, 0.06, 0.0, 0.9],
        };
        assert_eq!(style.opacities(450.0), (0.0, 0.5));
    }

    #[test]
    fn highlight_over_a_texel() {
        let red = [1.0, 0.0, 0.0, 1.0];
        // Middle of the strip: strength smoothstep(0.8) = 0.896; a transparent texel turns red, opacity 0.696.
        let [r, g, b, a] = highlight_texel([0.0, 0.0, 0.0, 0.0], red, 0.5, 0.0);
        assert!((r - 0.896).abs() < 1e-9 && g == 0.0 && b == 0.0, "{r}");
        assert!((a - 0.696).abs() < 1e-9, "{a}");
        // Edge of the strip: strength smoothstep(0.3) = 0.216; an opaque texel holds back 0.35 of it: no colour.
        let edge = highlight_texel([0.1, 0.1, 0.1, 1.0], red, 0.0, 0.0);
        assert_eq!(edge, [0.1, 0.1, 0.1, 1.0]);
        // No highlight alpha: nothing changes.
        assert_eq!(highlight_texel([0.2, 0.3, 0.4, 0.5], [1.0, 1.0, 1.0, 0.0], 0.5, 0.0), [0.2, 0.3, 0.4, 0.5]);
        // The pulse at its top: smoothstep(0.95) = 0.99275; at its bottom smoothstep(0.65) = 0.71825.
        let [top, ..] = highlight_texel([0.0; 4], red, 0.5, 1.0);
        let [bottom, ..] = highlight_texel([0.0; 4], red, 0.5, -1.0);
        assert!((top - 0.99275).abs() < 1e-9 && (bottom - 0.71825).abs() < 1e-9, "{top} {bottom}");
        // The sine is clamped: beyond ±1 nothing grows.
        assert_eq!(highlight_texel([0.0; 4], red, 0.5, 3.0), highlight_texel([0.0; 4], red, 0.5, 1.0));
    }

    #[test]
    fn srgb_curve() {
        assert_eq!(srgb_to_linear(0.0), 0.0);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-12);
        assert!((srgb_to_linear(0.5) - 0.214_041).abs() < 1e-6);
        assert_eq!(srgb_to_linear(0.04), 0.04 / 12.92);
        assert_eq!(srgb_to_linear(2.0), srgb_to_linear(1.0), "clamped");
    }

    #[test]
    fn pulse_clock_and_steps() {
        assert_eq!(pulse_sine(0.0), 0.0);
        assert!((pulse_sine(std::f64::consts::PI / 5.0) - 1.0).abs() < 1e-12, "a quarter period at 2.5 rad/s");
        assert_eq!(pulse_sine(f64::NAN), 0.0);
        assert_eq!(pulse_step_sine(0), -1.0);
        assert_eq!(pulse_step_sine(PULSE_STEPS - 1), 1.0);
        assert_eq!(pulse_step_sine(PULSE_STEPS / 2), 0.0);
        assert_eq!(pulse_step_position(-1.0), 0.0);
        assert_eq!(pulse_step_position(0.0), (PULSE_STEPS / 2) as f64);
        assert_eq!(pulse_step_position(5.0), (PULSE_STEPS - 1) as f64);
        for step in 0..PULSE_STEPS {
            assert!((pulse_step_position(pulse_step_sine(step)) - step as f64).abs() < 1e-12);
        }
    }

    #[test]
    fn profile_and_its_running_sum() {
        // 2 × 4 texture: rows 1 and 2 black at alpha 255 and 51, rows 0 and 3 transparent.
        let row = |c: [u8; 4]| [c, c];
        let pixels = [row([9, 9, 9, 0]), row([0, 0, 0, 255]), row([255, 0, 0, 51]), row([0, 0, 0, 0])].concat();
        let profile = BorderProfile::from_image(&dds::Image { width: 2, height: 4, pixels });
        assert_eq!(profile.samples.len(), PROFILE_SAMPLES);
        assert_eq!(profile.samples[0], [0.0; 4]);
        assert_eq!(profile.samples[PROFILE_SAMPLES / 4], [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(profile.samples[PROFILE_SAMPLES / 2], [0.2, 0.0, 0.0, 0.2]);
        let sums = profile.cumulative();
        assert_eq!(sums.len(), PROFILE_SAMPLES + 1);
        let total = sums[PROFILE_SAMPLES];
        assert!((total[3] - 0.3).abs() < 1e-6, "mean alpha (1 + 0.2) / 4");
        assert!((total[0] - 0.05).abs() < 1e-6);
        assert!((sums[PROFILE_SAMPLES / 2][3] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn plain_profiles_are_in_linear_light() {
        // A mid grey at alpha 102 (0.4): its colour is decoded from sRGB, then multiplied by the alpha.
        let profile =
            BorderProfile::from_image(&dds::Image { width: 1, height: 1, pixels: vec![[188, 188, 188, 102]] });
        let expected = srgb_to_linear(188.0 / 255.0) * 0.4;
        for c in 0..3 {
            assert!((f64::from(profile.samples[0][c]) - expected).abs() < 1e-6, "{:?}", profile.samples[0]);
        }
        assert!((profile.samples[0][3] - 0.4).abs() < 1e-6);
    }
}
