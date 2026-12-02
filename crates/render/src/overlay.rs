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
//! - Opacity: 1 on the edge, falling linearly with depth into the band to an interior floor. The floor comes from the
//!   camera height; [`far_camera_interior_opacity`] is the floor with the camera at its highest (shader constants
//!   below). **Guess:** the fall is linear in the Euclidean distance to the edge.
//! - Painted on the CPU for the far camera only; the near-camera look (a thin band, almost no fill) needs the GPU
//!   and is to come with it.
//! - Water, unowned land and owners without a colour are left as terrain.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use data::defines::Defines;
use data::{Database, Tag};
use map::{NO_PROVINCE, ProvinceMap, Raster};

use crate::colors::political_color;
use crate::political::{PoliticalLayout, ProvinceClass};

/// `GB_CAM_MAX_FILLING_CLAMP` (`gfx/FX/constants.fxh`): the camera term of the fill is clamped to this at the
/// highest camera.
pub const GB_CAM_MAX_FILLING_CLAMP: f32 = 0.8;
/// `GB_THRESHOLD` (`gfx/FX/constants.fxh`): camera term at which the interior fill starts to fade.
pub const GB_THRESHOLD: f32 = 0.05;
/// `GB_THRESHOLD2` (`gfx/FX/constants.fxh`): width of that fade in the camera term.
pub const GB_THRESHOLD2: f32 = 0.25;

/// Opacity of the country colour deep inside a country with the camera at its highest, from the shader constants
/// above: the camera term is `1 − GB_CAM_MAX_FILLING_CLAMP` and the interior keeps `1 − (term − GB_THRESHOLD) /
/// GB_THRESHOLD2` of the colour (0.4 with the shipped values).
pub fn far_camera_interior_opacity() -> f32 {
    let term = 1.0 - GB_CAM_MAX_FILLING_CLAMP;
    (1.0 - (term - GB_THRESHOLD) / GB_THRESHOLD2).clamp(0.0, 1.0)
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
    /// Opacity of the colour deep inside a country (0..=1); the edge is always 1.
    pub interior_opacity: f32,
}

impl OverlayStyle {
    /// Widths and sizes from the defines, interior opacity for the far camera.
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
            interior_opacity: far_camera_interior_opacity(),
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
        let depth = (distance / band_width.max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
        let floor = self.interior_opacity.clamp(0.0, 1.0);
        1.0 - depth * (1.0 - floor)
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
    let mut colours = BTreeMap::new();
    for class in layout.classes.values() {
        if let ProvinceClass::Land { owner: Some(tag), .. } = class
            && let Some(colour) = db.countries.get(*tag).and_then(political_color)
        {
            colours.insert(*tag, colour);
        }
    }
    paint_with_colours(map, layout, &colours, terrain, style)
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

    // Owner key per province: 0 = nothing drawn, 1.. = index into `owner_colour` + 1. Keys follow the order of
    // `colours` (a BTreeMap), so they are deterministic.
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

    let distance = edge_distance(&keys, w as usize, h as usize);

    let pixels: Vec<[u8; 4]> = (0..keys.len())
        .into_par_iter()
        .map(|i| {
            let base = terrain.as_slice()[i];
            let key = usize::from(keys[i]);
            let Some(colour) = key.checked_sub(1).and_then(|k| owner_colour.get(k)) else { return base };
            let alpha = style.opacity(distance[i], band[key]);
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
        assert!((far_camera_interior_opacity() - 0.4).abs() < 1e-6);
        let style = OverlayStyle { thickness: (5.0, 25.0), size: (300.0, 9000.0), interior_opacity: 0.4 };
        assert_eq!(style.band_width(0), 5.0);
        assert_eq!(style.band_width(300 * 300), 5.0);
        assert_eq!(style.band_width(4650 * 4650), 15.0);
        assert_eq!(style.band_width(9000 * 9000), 25.0);
        assert_eq!(style.band_width(u64::MAX), 25.0);
        assert_eq!(style.opacity(0.0, 10.0), 1.0);
        assert!((style.opacity(5.0, 10.0) - 0.7).abs() < 1e-6);
        assert!((style.opacity(10.0, 10.0) - 0.4).abs() < 1e-6);
        assert!((style.opacity(f32::INFINITY, 10.0) - 0.4).abs() < 1e-6);
    }
}
