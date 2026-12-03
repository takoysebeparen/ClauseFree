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
//!
//! Ours (own design and guesses, recorded in `CANON.md`):
//!
//! - A border runs along the pixel edges between two provinces of `provinces.bmp`. Edges are joined into chains that
//!   end where three or more borders meet or where the pair of provinces changes; a chain's points are the corner it
//!   starts at, the middles of its pixel edges and the corner it ends at, smoothed [`SMOOTHING_PASSES`] times with
//!   the ends kept in place, so that lines meet at their junctions. The original's lines are smooth (oracle M1); how
//!   it smooths them is not known.
//! - Which pairs get which line ([`LineKind::between`]): land against land by owner, state and province; sea against
//!   sea by strategic region; coasts and lakes get none (none is seen on the oracle M1 screenshots).
//! - The window draws the lines with the GPU from a grid of segments ([`SegmentGrid`]) and the textures' profiles
//!   across the line ([`BorderProfile`]), box-filtered over the screen pixel so that a line narrower than a pixel
//!   stays continuous and faint, as the original's sea lines do with the camera far away.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use data::Database;
use data::defines::Defines;
use data::provinces::ProvinceId;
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
    /// Between two sea provinces of different strategic regions.
    SeaRegion,
}

impl LineKind {
    pub const ALL: [LineKind; 5] =
        [LineKind::Province, LineKind::State, LineKind::Sea, LineKind::Country, LineKind::SeaRegion];

    /// Index in [`LineKind::ALL`] (also the number the GPU uses).
    pub fn index(self) -> u32 {
        self as u32
    }

    /// The texture drawn across the line (detail level 0).
    pub fn texture_path(self) -> &'static str {
        match self {
            LineKind::Province => "map/terrain/border_province_0.dds",
            LineKind::State => "map/terrain/border_state_0.dds",
            LineKind::Sea => "map/terrain/border_sea_0.dds",
            LineKind::Country => "map/terrain/border_country_0.dds",
            LineKind::SeaRegion => "map/terrain/border_sea_region_0.dds",
        }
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

/// Strategic region of every province that has one.
pub fn regions(db: &Database) -> BTreeMap<ProvinceId, RegionId> {
    let mut out = BTreeMap::new();
    for (id, region) in &db.strategic_regions.by_id {
        for p in &region.provinces {
            out.entry(*p).or_insert(*id);
        }
    }
    out
}

/// What decides the line between two pixels: dense per-province lookups (read only, never iterated).
struct Classes {
    class: HashMap<u32, ProvinceClass>,
    region: HashMap<u32, RegionId>,
}

impl Classes {
    fn new(layout: &PoliticalLayout, regions: &BTreeMap<ProvinceId, RegionId>) -> Classes {
        Classes {
            class: layout.classes.iter().map(|(id, c)| (id.0, *c)).collect(),
            region: regions.iter().map(|(id, r)| (id.0, *r)).collect(),
        }
    }

    fn kind(&self, a: u32, b: u32) -> Option<LineKind> {
        if a == b || a == NO_PROVINCE || b == NO_PROVINCE {
            return None;
        }
        let (ca, cb) = (*self.class.get(&a)?, *self.class.get(&b)?);
        LineKind::between(ca, cb, self.region.get(&a).copied(), self.region.get(&b).copied())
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
        let north = (y > 0).then_some((Edge::V(x, y - 1), 0, -1));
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
pub fn lines(map: &ProvinceMap, layout: &PoliticalLayout, regions: &BTreeMap<ProvinceId, RegionId>) -> Vec<Line> {
    let classes = Classes::new(layout, regions);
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
/// × alpha (r, g, b, 0..1) and alpha. The shipped border textures are (nearly) constant along their length, so the
/// profile keeps what they show; the small variation along `border_sea_region` is lost.
#[derive(Debug, Clone, PartialEq)]
pub struct BorderProfile {
    /// [`PROFILE_SAMPLES`] samples from one side of the strip (texture row 0) to the other.
    pub samples: Vec<[f32; 4]>,
}

impl BorderProfile {
    /// The profile of a decoded texture (rows across the line, columns along it), resampled to [`PROFILE_SAMPLES`].
    pub fn from_image(image: &dds::Image) -> BorderProfile {
        let (w, h) = (image.width.max(1) as usize, image.height as usize);
        let mut rows = Vec::with_capacity(h);
        for y in 0..h {
            let mut sum = [0f64; 4];
            for x in 0..w {
                let p = image.pixels.get(y * w + x).copied().unwrap_or([0; 4]);
                let a = f64::from(p[3]) / 255.0;
                for c in 0..3 {
                    sum[c] += f64::from(p[c]) / 255.0 * a;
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

/// The profiles of all line kinds, in the order of [`LineKind::ALL`].
pub fn load_profiles(vfs: &Vfs) -> Result<Vec<BorderProfile>, BorderError> {
    LineKind::ALL
        .iter()
        .map(|kind| {
            let path = kind.texture_path();
            let bytes = vfs.read(path).map_err(BorderError::Vfs)?;
            let image = dds::Dds::parse(&bytes)
                .and_then(|d| d.decode(0))
                .map_err(|error| BorderError::Dds { path: path.to_string(), error })?;
            Ok(BorderProfile::from_image(&image))
        })
        .collect()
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
        let style = BorderStyle { width: 1.5, province_fade: (200.0, 300.0), state_fade: (400.0, 500.0) };
        assert_eq!(style.opacities(450.0), (0.0, 0.5));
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
}
