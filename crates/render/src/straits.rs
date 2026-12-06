//! Sea crossings ("straits"): the red dashes the original draws over the water between two land provinces that an
//! `adjacencies.csv` line of type `sea` connects (`docs/CANON.md`, "Strait crossings"; oracle M2).
//!
//! Facts: the crossings come from `map/adjacencies.csv` (`From;To;Type=sea;Through;start_x;start_y;stop_x;stop_y`,
//! 151 lines on 1.20, 12 of them with coordinates); the original draws a textured quad with
//! `map/terrain/strait.dds` (two dashes per repeat along its length, one narrow opaque column across it) blended by
//! the texture's alpha (`gfx/FX/strait.shader`, read for facts only). The `start`/`stop` coordinates count rows from
//! the bottom of the map (Denmark's are near y = 1620 of 2048, Panama's near 1009, New Britain's near 550).
//!
//! Ours (guesses, recorded in `CANON.md`):
//!
//! - Where no coordinates are given, the crossing runs between the closest pair of coast pixels of the two
//!   provinces (pixels next to water); with coordinates, between those two pixels.
//! - Lines naming an adjacency rule (on 1.20 the Kiel, Panama and Suez canals) get no dashes: the oracle shots show none
//!   over the Kiel canal; what the original draws for a canal is not known.
//! - The quad is [`StraitStyle::width`] map pixels wide and holds a whole number of texture repeats, the number
//!   nearest to its length over [`StraitStyle::period`] (at least one): the oracle M2 shots show 2 or 4 dashes,
//!   never an odd count. Both numbers are calibrated on those shots, not read from a file.
//! - The dashes are drawn in the colour and at the opacity measured on the original (oracle M4: nearly opaque light
//!   red, not the texture's dark red), keeping only the texture's shape ([`styled_texture`]), and laid over the map
//!   in linear light. Where the original's colour comes from is not known.

use std::collections::{BTreeMap, HashMap};

use data::Database;
use data::adjacencies::AdjacencyKind;
use data::provinces::ProvinceId;
use map::{NO_PROVINCE, ProvinceMap};

use crate::political::{PoliticalLayout, ProvinceClass};

/// A map pixel `(x, y)`, rows from the top.
type Pixel = (u32, u32);

/// One `sea` adjacency to draw: `(from, to, start, stop)`, `start`/`stop` in the file's coordinates (rows from the
/// bottom), `None` where the file has `-1`.
pub type Crossing = (ProvinceId, ProvinceId, Option<[i32; 2]>, Option<[i32; 2]>);

/// Texture of the crossing (detail level 0 has the mip chain).
pub const STRAIT_TEXTURE: &str = "map/terrain/strait.dds";

/// Size and look of the drawn crossing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StraitStyle {
    /// Width of the quad across the crossing (the texture's full width), map pixels.
    pub width: f32,
    /// Length of one texture repeat (two dashes) along the crossing, map pixels.
    pub period: f32,
    /// Colour of a dash, sRGB stored values.
    pub colour: [u8; 3],
    /// Opacity of a dash where the texture is most opaque.
    pub opacity: f32,
}

impl Default for StraitStyle {
    /// **Calibrated guesses.** Size (oracle M1 `political_europe_x8.png`, Danish straits, about 5.6 screen pixels
    /// per map pixel there by comparison with our `--scale 0.125` view): a dash 3 screen pixels across (0.55 map
    /// pixels) and two dashes with their gaps 10 screen pixels long (1.8 map pixels). The dash is the middle 12 of
    /// the texture's 64 columns, so the quad is about 3 map pixels wide. The closest-zoom shot of oracle M2 gives the
    /// same sizes at about 5 times the magnification.
    ///
    /// Look (oracle M4, nine dashes by day at 32 wheel steps): the water under a dash showing through by about 0.15
    /// (a dash changes by 1 to 2 levels where the water changes by 14), so an opacity of 0.85; the colour that,
    /// blended in linear light at that opacity over each dash's water, gives the measured dash, averaged over the
    /// nine: (148, 72, 99), spread about 6 to 10 levels.
    fn default() -> Self {
        StraitStyle { width: 3.0, period: 1.8, colour: [148, 72, 99], opacity: 0.85 }
    }
}

/// The crossing texture's mip levels recoloured for drawing: every texel takes `style.colour`, and its alpha is
/// scaled so that the most opaque texel of level 0 gets `style.opacity` (clamped to 1). Only the texture's shape
/// (where its dashes are, and their soft edges) is kept.
pub fn styled_texture(levels: &[dds::Image], style: &StraitStyle) -> Vec<dds::Image> {
    let peak = levels.first().and_then(|l| l.pixels.iter().map(|p| p[3]).max()).unwrap_or(0);
    let scale = if peak == 0 { 0.0 } else { style.opacity.clamp(0.0, 1.0) / (f32::from(peak) / 255.0) };
    let [r, g, b] = style.colour;
    levels
        .iter()
        .map(|level| dds::Image {
            width: level.width,
            height: level.height,
            pixels: level
                .pixels
                .iter()
                .map(|p| [r, g, b, (f32::from(p[3]) * scale).round().clamp(0.0, 255.0) as u8])
                .collect(),
        })
        .collect()
}

/// One crossing: the middle of the two end pixels in map pixels (x east, y south from the top-left corner; `b.x` may
/// lie past the map's edge when the crossing runs over the east-west seam), and how many texture repeats it holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strait {
    pub from: ProvinceId,
    pub to: ProvinceId,
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub repeats: u32,
}

impl Strait {
    pub fn length(&self) -> f32 {
        ((self.b[0] - self.a[0]).powi(2) + (self.b[1] - self.a[1]).powi(2)).sqrt()
    }
}

/// Every mip level of [`STRAIT_TEXTURE`] (missing small levels averaged, as for the terrain textures).
pub fn load_texture(vfs: &vfs::Vfs) -> Result<Vec<dds::Image>, crate::borders::BorderError> {
    use crate::borders::BorderError;
    let bytes = vfs.read(STRAIT_TEXTURE).map_err(BorderError::Vfs)?;
    let d = dds::Dds::parse(&bytes).map_err(|error| BorderError::Dds { path: STRAIT_TEXTURE.to_string(), error })?;
    let mut levels = Vec::new();
    for level in 0..d.levels().max(1) {
        levels.push(d.decode(level).map_err(|error| BorderError::Dds { path: STRAIT_TEXTURE.to_string(), error })?);
    }
    levels.truncate(crate::terrain::regular_chain_len(&levels).max(1));
    Ok(crate::terrain::complete_chain(levels))
}

/// The crossings as the GPU reads them: two RGBA values each, `[ax, ay, bx, by]` and `[repeats, 0, 0, 0]`.
pub fn gpu_data(straits: &[Strait]) -> Vec<[f32; 4]> {
    straits.iter().flat_map(|s| [[s.a[0], s.a[1], s.b[0], s.b[1]], [s.repeats as f32, 0.0, 0.0, 0.0]]).collect()
}

/// A crossing that could not be placed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unplaced {
    pub from: ProvinceId,
    pub to: ProvinceId,
    pub reason: &'static str,
}

/// The crossings of every `sea` adjacency without an adjacency rule, in file order, and the ones that could not be
/// placed.
pub fn straits(
    map: &ProvinceMap,
    layout: &PoliticalLayout,
    db: &Database,
    style: &StraitStyle,
) -> (Vec<Strait>, Vec<Unplaced>) {
    let pairs: Vec<Crossing> = db
        .adjacencies
        .list
        .iter()
        .filter(|a| a.kind == AdjacencyKind::Sea && a.rule.is_none())
        .map(|a| (a.from, a.to, a.start, a.stop))
        .collect();
    place(map, layout, &pairs, style)
}

/// [`straits`] for given pairs `(from, to, start, stop)` (`start`/`stop` in the file's coordinates, rows from the
/// bottom).
pub fn place(
    map: &ProvinceMap,
    layout: &PoliticalLayout,
    pairs: &[Crossing],
    style: &StraitStyle,
) -> (Vec<Strait>, Vec<Unplaced>) {
    let water: HashMap<u32, bool> =
        layout.classes.iter().map(|(id, c)| (id.0, matches!(c, ProvinceClass::Water { .. }))).collect();
    let mut coasts: BTreeMap<ProvinceId, Vec<Pixel>> = BTreeMap::new();
    let mut out = Vec::new();
    let mut unplaced = Vec::new();
    let (w, h) = (map.width(), map.height());
    for &(from, to, start, stop) in pairs {
        let ends = match (start, stop) {
            (Some(s), Some(e)) => {
                let flip = |p: [i32; 2]| -> Option<(u32, u32)> {
                    let x = u32::try_from(p[0]).ok().filter(|&x| x < w)?;
                    let y = u32::try_from(p[1]).ok().filter(|&y| y < h)?;
                    Some((x, h - 1 - y))
                };
                match (flip(s), flip(e)) {
                    (Some(a), Some(b)) => Some((a, b)),
                    _ => {
                        unplaced.push(Unplaced { from, to, reason: "coordinates outside the map" });
                        continue;
                    }
                }
            }
            _ => None,
        };
        let ends = match ends {
            Some(e) => e,
            None => {
                for id in [from, to] {
                    coasts.entry(id).or_insert_with(|| coast_pixels(map, &water, id));
                }
                let empty = Vec::new();
                let ca = coasts.get(&from).unwrap_or(&empty);
                let cb = coasts.get(&to).unwrap_or(&empty);
                match closest_pair(ca, cb, w) {
                    Some(e) => e,
                    None => {
                        unplaced.push(Unplaced { from, to, reason: "a province has no coast pixel" });
                        continue;
                    }
                }
            }
        };
        let a = [ends.0.0 as f32 + 0.5, ends.0.1 as f32 + 0.5];
        // Put b next to a across the seam if that is shorter.
        let mut bx = ends.1.0 as f32 + 0.5;
        let wf = w as f32;
        if bx - a[0] > wf / 2.0 {
            bx -= wf;
        } else if a[0] - bx > wf / 2.0 {
            bx += wf;
        }
        let b = [bx, ends.1.1 as f32 + 0.5];
        let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let repeats = (length / style.period.max(f32::MIN_POSITIVE)).round().max(1.0) as u32;
        out.push(Strait { from, to, a, b, repeats });
    }
    (out, unplaced)
}

/// Pixels of province `id` with a water pixel left, right, above or below (left and right wrap), row by row.
fn coast_pixels(map: &ProvinceMap, water: &HashMap<u32, bool>, id: ProvinceId) -> Vec<Pixel> {
    let Some(extent) = map.extents.get(&id) else { return Vec::new() };
    let ids = map.ids();
    let (w, h) = (map.width(), map.height());
    let is_water =
        |x: u32, y: u32| ids.get(x, y).is_some_and(|&p| p != NO_PROVINCE && water.get(&p).copied().unwrap_or(false));
    let b = extent.bounds;
    let mut out = Vec::new();
    for y in b.min_y..=b.max_y.min(h.saturating_sub(1)) {
        for x in b.min_x..=b.max_x.min(w.saturating_sub(1)) {
            if ids.get(x, y) != Some(&id.0) {
                continue;
            }
            let left = (x + w - 1) % w;
            let right = (x + 1) % w;
            let near = is_water(left, y)
                || is_water(right, y)
                || (y > 0 && is_water(x, y - 1))
                || (y + 1 < h && is_water(x, y + 1));
            if near {
                out.push((x, y));
            }
        }
    }
    out
}

/// The closest pair (first found among equals) between two pixel lists, distances wrapping east-west.
fn closest_pair(a: &[Pixel], b: &[Pixel], w: u32) -> Option<(Pixel, Pixel)> {
    let mut best: Option<(u64, Pixel, Pixel)> = None;
    for &p in a {
        for &q in b {
            let dx = p.0.abs_diff(q.0);
            let dx = u64::from(dx.min(w - dx.min(w)));
            let dy = u64::from(p.1.abs_diff(q.1));
            let d = dx * dx + dy * dy;
            if best.is_none_or(|(bd, _, _)| d < bd) {
                best = Some((d, p, q));
            }
        }
    }
    best.map(|(_, p, q)| (p, q))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closest_pair_wraps() {
        let a = [(0, 5), (3, 5)];
        let b = [(9, 5), (6, 9)];
        // Width 10: (0, 5) and (9, 5) are neighbours across the seam.
        assert_eq!(closest_pair(&a, &b, 10), Some(((0, 5), (9, 5))));
        assert_eq!(closest_pair(&a, &b, 100), Some(((3, 5), (6, 9))));
        assert_eq!(closest_pair(&a, &[], 10), None);
    }

    #[test]
    fn styled_texture_keeps_the_shape() {
        let level0 = dds::Image { width: 3, height: 1, pixels: vec![[49, 4, 8, 191], [0, 0, 0, 0], [49, 4, 8, 128]] };
        let level1 = dds::Image { width: 1, height: 1, pixels: vec![[20, 2, 3, 96]] };
        let style = StraitStyle { colour: [148, 72, 99], opacity: 0.85, ..StraitStyle::default() };
        let out = styled_texture(&[level0, level1], &style);
        assert_eq!(out.len(), 2);
        // 191 -> 0.85 × 255 = 216.75; 128 -> 128 × 216.75 / 191 = 145.3; 96 -> 108.9.
        assert_eq!(out[0].pixels, vec![[148, 72, 99, 217], [148, 72, 99, 0], [148, 72, 99, 145]]);
        assert_eq!(out[1].pixels, vec![[148, 72, 99, 109]]);
        // An empty texture stays transparent.
        let empty = styled_texture(&[dds::Image { width: 1, height: 1, pixels: vec![[1, 2, 3, 0]] }], &style);
        assert_eq!(empty[0].pixels, vec![[148, 72, 99, 0]]);
        assert!(styled_texture(&[], &style).is_empty());
    }
}
