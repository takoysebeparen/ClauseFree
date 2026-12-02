//! Country colours over the terrain, as the original shows its political map (`docs/M6_MAP.md`, step 5 follow-up).
//!
//! In the original the owner's colour is strongest along a country's edge (borders with other countries, and coasts)
//! and fades towards its interior, where the terrain shows through. How wide the strong band is depends on the
//! country's area and how far it fades depends on the camera height. Facts and guesses (`docs/CANON.md`, "Country
//! colours over the terrain"):
//!
//! - Band width: `NDefines.NGraphics.GRADIENT_BORDERS_THICKNESS_COUNTRY_LOW/HIGH` map pixels, between countries at
//!   `GRADIENT_BORDERS_FIELD_COUNTRY_LOW/HIGH` (`common/defines/00_graphics.lua`, whose comment says "country area in
//!   sum of pixels ... the value is squared"). **Guess:** the field values are compared after squaring, i.e. with the
//!   square root of the country's area in province-map pixels, and the width is interpolated linearly in between
//!   and clamped outside. Chosen over comparing the plain area because only it gives the narrow edge band with an
//!   even interior seen in the original (oracle M1, `europe_x2`); the plain area gives every large country a 25-pixel
//!   soft fade.
//! - Opacity: 1 on the edge, falling with depth into the band at a rate set by the camera height ([`camera_fade`]):
//!   with the camera high the interior keeps 0.4 of the colour, close up only a thin band at the edge stays.
//!   **Guess:** the fall is linear in the Euclidean distance to the edge.
//! - [`paint`] paints on the CPU at one camera height (used for `--export` and tests). The window draws the same with
//!   the GPU from [`layers`] at the current camera height.
//! - Water, unowned land and owners without a colour are left as terrain.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use data::defines::Defines;
use data::{Database, Tag};
use map::{NO_PROVINCE, ProvinceMap, Raster};

use crate::colors::political_color;
use crate::political::{PoliticalLayout, ProvinceClass};

/// `GB_CAM_MIN` (`gfx/FX/constants.fxh`): camera height (world units = map pixels) at and below which the fill is
/// at its thinnest.
pub const GB_CAM_MIN: f32 = 100.0;
/// `GB_CAM_MAX` (`gfx/FX/constants.fxh`): camera height at and above which the fill is at its fullest.
pub const GB_CAM_MAX: f32 = 350.0;
/// `GB_CAM_MAX_FILLING_CLAMP` (`gfx/FX/constants.fxh`): the camera term of the fill is clamped to this at the
/// highest camera.
pub const GB_CAM_MAX_FILLING_CLAMP: f32 = 0.8;
/// `GB_THRESHOLD` (`gfx/FX/constants.fxh`): camera term at which the interior fill starts to fade.
pub const GB_THRESHOLD: f32 = 0.05;
/// `GB_THRESHOLD2` (`gfx/FX/constants.fxh`): width of that fade in the camera term.
pub const GB_THRESHOLD2: f32 = 0.25;

/// How fast the colour fades with depth into the band at camera height `height`: the opacity at relative depth `d`
/// (0 on the edge, 1 at the band width and beyond) is `1 − min(d × fade, 1)`. From the shader constants above: the
/// camera height is normalised between `GB_CAM_MIN` and `GB_CAM_MAX`, clamped at `GB_CAM_MAX_FILLING_CLAMP`, turned
/// into the term `1 − that`, and the fade is `(term − GB_THRESHOLD) / GB_THRESHOLD2`. With the shipped values the
/// fade is 0.6 from a height of 300 up (the interior keeps 0.4 of the colour) and 3.8 at 100 and below (only the
/// outer quarter of the band keeps any colour).
pub fn camera_fade(height: f32) -> f32 {
    let h = if height.is_finite() { height } else { GB_CAM_MAX };
    let normalised = ((h.clamp(GB_CAM_MIN, GB_CAM_MAX) - GB_CAM_MIN) / (GB_CAM_MAX - GB_CAM_MIN)).clamp(0.0, 1.0);
    let term = 1.0 - normalised.min(GB_CAM_MAX_FILLING_CLAMP);
    ((term - GB_THRESHOLD) / GB_THRESHOLD2).max(0.0)
}

/// [`camera_fade`] with the camera at its highest (0.6 with the shipped values).
pub fn far_camera_fade() -> f32 {
    camera_fade(f32::INFINITY)
}

const DEFINES_SECTION: &str = "NDefines.NGraphics";

#[derive(Debug, Clone, PartialEq)]
pub enum OverlayError {
    /// A define is missing or not a number.
    Define(String),
    /// The terrain image does not have the province map's size.
    Size { terrain: (u32, u32), map: (u32, u32) },
}

impl fmt::Display for OverlayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OverlayError::Define(key) => write!(f, "{DEFINES_SECTION}.{key} is missing or not a number"),
            OverlayError::Size { terrain, map } => {
                write!(f, "terrain image is {}x{}, province map is {}x{}", terrain.0, terrain.1, map.0, map.1)
            }
        }
    }
}

impl std::error::Error for OverlayError {}

/// How the country colour is laid over the terrain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayStyle {
    /// Band width in map pixels for the smallest and the largest countries.
    pub thickness: (f32, f32),
    /// Country size (square root of its area in province-map pixels) at which those widths apply.
    pub size: (f32, f32),
    /// How fast the colour fades with depth into the band ([`camera_fade`]).
    pub fade: f32,
}

impl OverlayStyle {
    /// Widths and sizes from the defines, fade for the far camera.
    pub fn from_defines(defines: &Defines) -> Result<OverlayStyle, OverlayError> {
        let number = |key: &str| -> Result<f32, OverlayError> {
            let value = defines
                .number(&format!("{DEFINES_SECTION}.{key}"))
                .ok_or_else(|| OverlayError::Define(key.to_string()))?;
            Ok((value.raw() as f64 / common::Fixed::SCALE as f64) as f32)
        };
        Ok(OverlayStyle {
            thickness: (
                number("GRADIENT_BORDERS_THICKNESS_COUNTRY_LOW")?,
                number("GRADIENT_BORDERS_THICKNESS_COUNTRY_HIGH")?,
            ),
            size: (number("GRADIENT_BORDERS_FIELD_COUNTRY_LOW")?, number("GRADIENT_BORDERS_FIELD_COUNTRY_HIGH")?),
            fade: far_camera_fade(),
        })
    }

    /// Band width in map pixels for a country of `area` pixels (at least one pixel).
    pub fn band_width(&self, area: u64) -> f32 {
        let (lo, hi) = self.size;
        let size = (area as f64).sqrt() as f32;
        let t = if hi > lo {
            ((size - lo) / (hi - lo)).clamp(0.0, 1.0)
        } else if size >= hi {
            1.0
        } else {
            0.0
        };
        (self.thickness.0 + (self.thickness.1 - self.thickness.0) * t).max(1.0)
    }

    /// Opacity of the colour at `distance` map pixels from the country's edge (0 on the edge pixel itself).
    pub fn opacity(&self, distance: f32, band_width: f32) -> f32 {
        1.0 - (relative_depth(distance, band_width) * self.fade.max(0.0)).min(1.0)
    }
}

/// Depth into the band: 0 on the edge, 1 at the band width and beyond.
fn relative_depth(distance: f32, band_width: f32) -> f32 {
    (distance / band_width.max(f32::MIN_POSITIVE)).clamp(0.0, 1.0)
}

/// Per-pixel inputs of the GPU overlay: the owner's colour and the relative depth into its band.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayLayers {
    /// Owner's colour; alpha 255 where a colour is drawn, and all four channels 0 on water, unowned land and owners
    /// without a colour (so the colour is "premultiplied": filtering between the two keeps the colour's hue).
    pub colour: Raster<[u8; 4]>,
    /// Relative depth into the band ([`OverlayStyle::opacity`]) × 255, rounded; 255 where no colour is drawn.
    pub depth: Raster<u8>,
}

/// The owners' colours of the country files.
pub fn owner_colours(layout: &PoliticalLayout, db: &Database) -> BTreeMap<Tag, [u8; 3]> {
    let mut colours = BTreeMap::new();
    for class in layout.classes.values() {
        if let ProvinceClass::Land { owner: Some(tag), .. } = class
            && let Some(colour) = db.countries.get(*tag).and_then(political_color)
        {
            colours.insert(*tag, colour);
        }
    }
    colours
}

/// The layers the GPU overlay reads; band widths from `style` (its fade is not used: the GPU applies its own).
pub fn layers(
    map: &ProvinceMap,
    layout: &PoliticalLayout,
    colours: &BTreeMap<Tag, [u8; 3]>,
    style: &OverlayStyle,
) -> OverlayLayers {
    use rayon::prelude::*;
    let field = CountryField::build(map, layout, colours, style);
    let (w, h) = (map.width(), map.height());
    let (colour, depth): (Vec<[u8; 4]>, Vec<u8>) = (0..field.keys.len())
        .into_par_iter()
        .map(|i| match field.colour_at(i) {
            Some(c) => {
                let d = relative_depth(field.distance[i], field.band[usize::from(field.keys[i])]);
                ([c[0], c[1], c[2], 255], (d * 255.0).round() as u8)
            }
            None => ([0, 0, 0, 0], 255),
        })
        .unzip();
    OverlayLayers {
        colour: Raster::from_vec(w, h, colour).unwrap_or_else(|| Raster::from_fn(0, 0, |_, _| [0; 4])),
        depth: Raster::from_vec(w, h, depth).unwrap_or_else(|| Raster::from_fn(0, 0, |_, _| 0)),
    }
}

/// Owner key, band width and edge distance per pixel.
struct CountryField {
    /// Per pixel: 0 = nothing drawn, k = owner `owner_colour[k − 1]`.
    keys: Vec<u16>,
    owner_colour: Vec<[u8; 3]>,
    /// Band width per key.
    band: Vec<f32>,
    distance: Vec<f32>,
}

impl CountryField {
    fn build(
        map: &ProvinceMap,
        layout: &PoliticalLayout,
        colours: &BTreeMap<Tag, [u8; 3]>,
        style: &OverlayStyle,
    ) -> CountryField {
        // Keys follow the order of `colours` (a BTreeMap), so they are deterministic.
        let key_of_tag: BTreeMap<Tag, u16> = colours.keys().zip(1u16..).map(|(t, k)| (*t, k)).collect();
        let owner_colour: Vec<[u8; 3]> = colours.values().copied().collect();
        let mut key_of_province: HashMap<u32, u16> = HashMap::new();
        for (id, class) in &layout.classes {
            if let ProvinceClass::Land { owner: Some(tag), .. } = class
                && let Some(&key) = key_of_tag.get(tag)
            {
                key_of_province.insert(id.0, key);
            }
        }
        let keys: Vec<u16> = map
            .ids()
            .as_slice()
            .iter()
            .map(|&id| if id == NO_PROVINCE { 0 } else { key_of_province.get(&id).copied().unwrap_or(0) })
            .collect();
        let mut area = vec![0u64; owner_colour.len() + 1];
        for &k in &keys {
            area[usize::from(k)] += 1;
        }
        let band: Vec<f32> = area.iter().map(|&a| style.band_width(a)).collect();
        let distance = edge_distance(&keys, map.width() as usize, map.height() as usize);
        CountryField { keys, owner_colour, band, distance }
    }

    fn colour_at(&self, i: usize) -> Option<[u8; 3]> {
        usize::from(self.keys[i]).checked_sub(1).and_then(|k| self.owner_colour.get(k)).copied()
    }
}

/// Paints the owners' colours over `terrain` (same size as the province map), with colours from the country files.
pub fn paint(
    map: &ProvinceMap,
    layout: &PoliticalLayout,
    db: &Database,
    terrain: &Raster<[u8; 4]>,
    style: &OverlayStyle,
) -> Result<Raster<[u8; 4]>, OverlayError> {
    paint_with_colours(map, layout, &owner_colours(layout, db), terrain, style)
}

/// [`paint`] with the owners' colours given directly (owners missing from `colours` are left as terrain).
pub fn paint_with_colours(
    map: &ProvinceMap,
    layout: &PoliticalLayout,
    colours: &BTreeMap<Tag, [u8; 3]>,
    terrain: &Raster<[u8; 4]>,
    style: &OverlayStyle,
) -> Result<Raster<[u8; 4]>, OverlayError> {
    use rayon::prelude::*;
    let (w, h) = (map.width(), map.height());
    if (terrain.width(), terrain.height()) != (w, h) {
        return Err(OverlayError::Size { terrain: (terrain.width(), terrain.height()), map: (w, h) });
    }

    let field = CountryField::build(map, layout, colours, style);
    let pixels: Vec<[u8; 4]> = (0..field.keys.len())
        .into_par_iter()
        .map(|i| {
            let base = terrain.as_slice()[i];
            let Some(colour) = field.colour_at(i) else { return base };
            let alpha = style.opacity(field.distance[i], field.band[usize::from(field.keys[i])]);
            let mix =
                |t: u8, c: u8| (f32::from(t) + (f32::from(c) - f32::from(t)) * alpha).round().clamp(0.0, 255.0) as u8;
            [mix(base[0], colour[0]), mix(base[1], colour[1]), mix(base[2], colour[2]), 255]
        })
        .collect();
    Ok(Raster::from_vec(w, h, pixels).unwrap_or_else(|| Raster::from_fn(0, 0, |_, _| [0; 4])))
}

/// For every pixel, the Euclidean distance in pixels to the nearest edge pixel: a pixel with a key other than 0 whose
/// left, right, upper or lower neighbour has another key. Left and right wrap around (the map wraps east-west);
/// the top and bottom rows have no neighbour beyond them. Pixels farther than any edge (no edge at all) get
/// `f32::INFINITY`.
pub fn edge_distance(keys: &[u16], w: usize, h: usize) -> Vec<f32> {
    use rayon::prelude::*;
    if w == 0 || h == 0 || keys.len() != w * h {
        return Vec::new();
    }
    let is_edge = |x: usize, y: usize| -> bool {
        let k = keys[y * w + x];
        if k == 0 {
            return false;
        }
        let left = keys[y * w + (x + w - 1) % w];
        let right = keys[y * w + (x + 1) % w];
        let up = if y > 0 { keys[(y - 1) * w + x] } else { k };
        let down = if y + 1 < h { keys[(y + 1) * w + x] } else { k };
        left != k || right != k || up != k || down != k
    };
    // Exact squared Euclidean distance transform, separable: first along each column, then along each row
    // (Felzenszwalb and Huttenlocher, "Distance Transforms of Sampled Functions", 2012).
    // Column results are whole numbers below 2^24 (or FAR), so f32 storage keeps them exact.
    let columns: Vec<Vec<f32>> = (0..w)
        .into_par_iter()
        .map(|x| {
            let f: Vec<f64> = (0..h).map(|y| if is_edge(x, y) { 0.0 } else { FAR }).collect();
            squared_distance_1d(&f).into_iter().map(|d| d as f32).collect()
        })
        .collect();
    let rows: Vec<Vec<f32>> = (0..h)
        .into_par_iter()
        .map(|y| {
            let f: Vec<f64> = (0..w).map(|x| f64::from(columns[x][y])).collect();
            squared_distance_1d(&f)
                .into_iter()
                .map(|d| if d >= FAR { f32::INFINITY } else { d.sqrt() as f32 })
                .collect()
        })
        .collect();
    rows.concat()
}

/// Stands for "no edge in this line"; far above any squared distance on a real map (and finite in f32).
const FAR: f64 = 1.0e20;

/// One-dimensional squared distance transform: `d[q] = min over p of (q − p)² + f[p]`, by the lower envelope of
/// parabolas. Computed in f64: `q²` exceeds the exact integer range of f32 on a map 5632 pixels wide.
fn squared_distance_1d(f: &[f64]) -> Vec<f64> {
    let n = f.len();
    let mut d = vec![FAR; n];
    if n == 0 {
        return d;
    }
    // Only sample points with a finite value can be parabola roots.
    let mut v: Vec<usize> = Vec::with_capacity(n);
    let mut z: Vec<f64> = Vec::with_capacity(n + 1);
    for q in 0..n {
        if f[q] >= FAR {
            continue;
        }
        let fq = f[q] + (q * q) as f64;
        // Drop parabolas hidden by the new one; `z` holds the left end of each kept parabola's range.
        while let Some(&p) = v.last() {
            let s = (fq - (f[p] + (p * p) as f64)) / (2.0 * (q as f64 - p as f64));
            if z.last().is_some_and(|&start| s <= start) {
                v.pop();
                z.pop();
            } else {
                z.push(s);
                break;
            }
        }
        if v.is_empty() {
            z.clear();
            z.push(f64::NEG_INFINITY);
        }
        v.push(q);
    }
    if v.is_empty() {
        return d;
    }
    z.push(f64::INFINITY);
    let mut k = 0;
    for (q, out) in d.iter_mut().enumerate() {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let p = v[k];
        let dq = q as f64 - p as f64;
        *out = dq * dq + f[p];
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_1d_is_exact() {
        let f = [FAR, FAR, 0.0, FAR, FAR, FAR, 0.0, FAR];
        assert_eq!(squared_distance_1d(&f), vec![4.0, 1.0, 0.0, 1.0, 4.0, 1.0, 0.0, 1.0]);
        assert_eq!(squared_distance_1d(&[FAR, FAR]), vec![FAR, FAR], "no edge");
        assert_eq!(squared_distance_1d(&[]), Vec::<f64>::new());
    }

    #[test]
    fn edge_distance_in_two_dimensions_and_across_the_seam() {
        // 7 × 5, one country (key 1) filling all but the first column, which is sea (key 0).
        let (w, h) = (7, 5);
        let keys: Vec<u16> = (0..w * h).map(|i| if i % w == 0 { 0 } else { 1 }).collect();
        let d = edge_distance(&keys, w, h);
        let at = |x: usize, y: usize| d[y * w + x];
        // Edges: column 1 (sea to the left) and column 6 (sea to the right, across the seam).
        for y in 0..h {
            assert_eq!(at(1, y), 0.0);
            assert_eq!(at(6, y), 0.0);
            assert_eq!(at(3, y), 2.0);
            assert_eq!(at(0, y), 1.0, "sea next to the edge");
        }
        // Diagonal distance is Euclidean, not city-block.
        let keys: Vec<u16> = (0..25).map(|i| if i == 0 { 2 } else { 1 }).collect();
        let d = edge_distance(&keys, 5, 5);
        // From (2, 2) the nearest edges are (1, 0) and (0, 1), both √5 away.
        assert_eq!(d[2 * 5 + 2], 5.0f32.sqrt());
        assert!(edge_distance(&[0; 4], 2, 2).iter().all(|v| v.is_infinite()), "no country, no edge");
        assert!(edge_distance(&[1; 3], 2, 2).is_empty(), "wrong size");
    }

    #[test]
    fn style_numbers() {
        assert!((far_camera_fade() - 0.6).abs() < 1e-6);
        assert!((camera_fade(3000.0) - 0.6).abs() < 1e-6);
        assert!((camera_fade(300.0) - 0.6).abs() < 1e-6, "the clamp at 0.8 is reached at 300");
        assert!((camera_fade(225.0) - 1.8).abs() < 1e-5, "halfway: term 0.5, (0.5 − 0.05) / 0.25");
        assert!((camera_fade(100.0) - 3.8).abs() < 1e-5);
        assert!((camera_fade(10.0) - 3.8).abs() < 1e-5);
        assert!((camera_fade(f32::NAN) - 0.6).abs() < 1e-6);
        let style = OverlayStyle { thickness: (5.0, 25.0), size: (300.0, 9000.0), fade: 0.6 };
        assert_eq!(style.band_width(0), 5.0);
        assert_eq!(style.band_width(300 * 300), 5.0);
        assert_eq!(style.band_width(4650 * 4650), 15.0);
        assert_eq!(style.band_width(9000 * 9000), 25.0);
        assert_eq!(style.band_width(u64::MAX), 25.0);
        assert_eq!(style.opacity(0.0, 10.0), 1.0);
        assert!((style.opacity(5.0, 10.0) - 0.7).abs() < 1e-6);
        assert!((style.opacity(10.0, 10.0) - 0.4).abs() < 1e-6);
        assert!((style.opacity(f32::INFINITY, 10.0) - 0.4).abs() < 1e-6);
        let near = OverlayStyle { fade: 3.8, ..style };
        assert_eq!(near.opacity(5.0, 10.0), 0.0, "close up the middle of the band is bare");
        assert!((near.opacity(1.0, 10.0) - 0.62).abs() < 1e-5);
    }
}
