//! The terrain view: atlas tiles chosen by `terrain.bmp`, tinted by the colour map, shaded by the normal map, and
//! water where the heightmap is below the water level (`docs/M6_MAP.md`, step 5).
//!
//! Painted on the CPU at the province bitmap's resolution (one atlas texel per map pixel), so it shows the map as
//! it looks from middle and far zoom; close-up detail needs the GPU and comes later. Constants taken from the
//! shipped shader files are facts (read for facts only, recorded in `docs/CANON.md`, "Map rendering"); everything
//! in [`TerrainStyle`] is a placeholder.

use std::fmt;

use data::Database;
use map::Raster;
use vfs::Vfs;

/// `TERRAIN_TILE_FREQ` (`gfx/FX/constants.fxh`): atlas tiles across the map height.
pub const TERRAIN_TILE_FREQ: u32 = 128;
/// `MAP_NUM_TILES` (`gfx/FX/constants.fxh`): the atlas is this many tiles wide and high.
pub const ATLAS_TILES: u32 = 4;
/// `COLORMAP_OVERLAY_STRENGTH` (`gfx/FX/constants.fxh`).
pub const COLORMAP_OVERLAY_STRENGTH: f32 = 0.75;
/// `WATER_COLOR_LIGHTNESS` (`gfx/FX/constants.fxh`): the water tint is the water colour map times this.
pub const WATER_COLOR_LIGHTNESS: f32 = 0.5;
/// Water level on the heightmap's 0..=255 scale: `gfx/FX/pdxwater.shader` divides the height by `95.7 / 255`.
pub const WATER_LEVEL: f32 = 95.7;
/// `gfx/FX/pdxmap.shader`, underwater pass: the tint fades into the sea floor between these heights (world units).
pub const UNDERWATER_FADE: (f32, f32) = (5.3, 13.0);
/// **Guess:** world height = heightmap value / 10 (with it, the water level 95.7 is 9.57, next to `WATER_HEIGHT =
/// 9.5` in `constants.fxh`).
pub const HEIGHT_PER_UNIT: f32 = 10.0;
/// `gfx/FX/pdxmap.shader`, underwater pass: the sea-floor texture repeats every this many map pixels.
pub const UNDERWATER_TILE_PIXELS: u32 = 32;

/// Texture files; not named in any data file, these are the paths found in the installation.
pub const ATLAS_PATH: &str = "map/terrain/atlas0.dds";
pub const COLORMAP_PATH: &str = "map/terrain/colormap_rgb_cityemissivemask_a.dds";
pub const WATER_COLORMAP_PATH: &str = "map/terrain/colormap_water_0.dds";
pub const UNDERWATER_PATH: &str = "map/terrain/underwater_terrain_0.dds";

/// Placeholder look; not measured from the original.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainStyle {
    /// Direction towards the sun as (east, up, north); flat ground keeps its colour, slopes towards the sun get
    /// lighter and slopes away darker.
    pub sun: [f32; 3],
    /// How strongly slopes are shaded (0 = no relief shading).
    pub relief: f32,
}

impl Default for TerrainStyle {
    fn default() -> Self {
        TerrainStyle { sun: [-0.5, 1.0, 0.5], relief: 1.0 }
    }
}

#[derive(Debug)]
pub enum TerrainError {
    Map(map::MapError),
    Vfs(vfs::VfsError),
    Dds {
        path: String,
        error: dds::DdsError,
    },
    /// A texture lacks the mip level needed for one texel per map pixel.
    MissingLevel {
        path: String,
        texels: u32,
    },
    /// Layers whose sizes do not fit the province map.
    Size(String),
}

impl fmt::Display for TerrainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TerrainError::Map(e) => write!(f, "{e}"),
            TerrainError::Vfs(e) => write!(f, "{e}"),
            TerrainError::Dds { path, error } => write!(f, "{path}: {error}"),
            TerrainError::MissingLevel { path, texels } => {
                write!(f, "{path}: no mip level with {texels} texels per tile")
            }
            TerrainError::Size(what) => write!(f, "{what}"),
        }
    }
}

impl std::error::Error for TerrainError {}

/// Everything the terrain view reads, decoded.
pub struct TerrainInputs {
    /// `terrain.bmp` palette index per map pixel.
    pub terrain: Raster<u8>,
    /// `heightmap.bmp` per map pixel.
    pub heights: Raster<u8>,
    /// `world_normal.bmp`, any size (sampled proportionally).
    pub normals: Raster<[u8; 3]>,
    /// Atlas at the mip level where one tile has as many texels as it covers map pixels.
    pub atlas: dds::Image,
    pub colormap: dds::Image,
    pub water_colormap: dds::Image,
    /// Sea floor at the level with one texel per map pixel.
    pub underwater: dds::Image,
    /// Atlas tile per `terrain.bmp` index (`None`: not in the graphical terrain table, or the lake marker 255).
    pub tile_of_index: [Option<u32>; 256],
}

/// Decodes `path`; with `per_repeat = Some((tiles, texels))`, the mip level at which each of the `tiles × tiles`
/// tiles is `texels` wide, otherwise the full-size level.
fn load_dds(vfs: &Vfs, path: &str, per_repeat: Option<(u32, u32)>) -> Result<dds::Image, TerrainError> {
    let bytes = vfs.read(path).map_err(TerrainError::Vfs)?;
    let d = dds::Dds::parse(&bytes).map_err(|error| TerrainError::Dds { path: path.to_string(), error })?;
    let level = match per_repeat {
        None => 0,
        Some((tiles, texels)) => (0..d.levels())
            .find(|&l| d.level_size(l).0 / tiles.max(1) == texels)
            .ok_or(TerrainError::MissingLevel { path: path.to_string(), texels })?,
    };
    d.decode(level).map_err(|error| TerrainError::Dds { path: path.to_string(), error })
}

impl TerrainInputs {
    /// Reads the layers and textures. `map_height` is the province map's height, which sets the tile size.
    pub fn load(vfs: &Vfs, db: &Database, map_size: (u32, u32)) -> Result<TerrainInputs, TerrainError> {
        use map::{MapLayer, load_indexed_layer, load_rgb_layer};
        let terrain = load_indexed_layer(vfs, MapLayer::Terrain).map_err(TerrainError::Map)?.indices;
        let heights = load_indexed_layer(vfs, MapLayer::Heightmap).map_err(TerrainError::Map)?.indices;
        let normals = load_rgb_layer(vfs, MapLayer::Normals).map_err(TerrainError::Map)?;
        for (name, w, h) in
            [("terrain.bmp", terrain.width(), terrain.height()), ("heightmap.bmp", heights.width(), heights.height())]
        {
            if (w, h) != map_size {
                return Err(TerrainError::Size(format!(
                    "{name} is {w} x {h}, provinces.bmp {} x {}",
                    map_size.0, map_size.1
                )));
            }
        }
        let tile_px = (map_size.1 / TERRAIN_TILE_FREQ).max(1);
        let atlas = load_dds(vfs, ATLAS_PATH, Some((ATLAS_TILES, tile_px)))?;
        let underwater = load_dds(vfs, UNDERWATER_PATH, Some((1, UNDERWATER_TILE_PIXELS)))?;
        let colormap = load_dds(vfs, COLORMAP_PATH, None)?;
        let water_colormap = load_dds(vfs, WATER_COLORMAP_PATH, None)?;
        let mut tile_of_index = [None; 256];
        for (i, slot) in tile_of_index.iter_mut().enumerate() {
            *slot =
                db.terrain.graphical_for_index(i as u8).map(|g| g.texture).filter(|t| *t < ATLAS_TILES * ATLAS_TILES);
        }
        Ok(TerrainInputs { terrain, heights, normals, atlas, colormap, water_colormap, underwater, tile_of_index })
    }
}

/// Marks a map pixel without an atlas tile in [`TerrainInputs::tile_raster`].
pub const NO_TILE: u8 = u8::MAX;

impl TerrainInputs {
    /// Atlas tile per map pixel (`NO_TILE` where `terrain.bmp`'s index has none), for the GPU map.
    pub fn tile_raster(&self) -> Raster<u8> {
        let tile = |index: u8| match self.tile_of_index[usize::from(index)] {
            Some(t) => u8::try_from(t).ok().filter(|t| *t != NO_TILE).unwrap_or(NO_TILE),
            None => NO_TILE,
        };
        let pixels = self.terrain.as_slice().iter().map(|&i| tile(i)).collect();
        Raster::from_vec(self.terrain.width(), self.terrain.height(), pixels)
            .unwrap_or_else(|| Raster::from_fn(0, 0, |_, _| NO_TILE))
    }
}

/// Full mip chains of the terrain textures, for the GPU map (largest level first).
pub struct TerrainTextures {
    pub atlas: Vec<dds::Image>,
    pub colormap: Vec<dds::Image>,
    pub water_colormap: Vec<dds::Image>,
    /// Sea floor; the GPU repeats it every [`UNDERWATER_TILE_PIXELS`] map pixels.
    pub underwater: Vec<dds::Image>,
}

impl TerrainTextures {
    pub fn load(vfs: &Vfs) -> Result<TerrainTextures, TerrainError> {
        Ok(TerrainTextures {
            atlas: load_chain(vfs, ATLAS_PATH)?,
            colormap: load_chain(vfs, COLORMAP_PATH)?,
            water_colormap: load_chain(vfs, WATER_COLORMAP_PATH)?,
            underwater: load_chain(vfs, UNDERWATER_PATH)?,
        })
    }
}

/// Decodes every mip level of `path`, keeping only the leading levels that halve as a GPU expects
/// ([`regular_chain_len`]).
fn load_chain(vfs: &Vfs, path: &str) -> Result<Vec<dds::Image>, TerrainError> {
    let bytes = vfs.read(path).map_err(TerrainError::Vfs)?;
    let d = dds::Dds::parse(&bytes).map_err(|error| TerrainError::Dds { path: path.to_string(), error })?;
    let mut levels = Vec::new();
    for level in 0..d.levels().max(1) {
        levels.push(d.decode(level).map_err(|error| TerrainError::Dds { path: path.to_string(), error })?);
    }
    let keep = regular_chain_len(&levels);
    levels.truncate(keep.max(1));
    Ok(complete_chain(levels))
}

/// Adds the missing smaller levels of a mip chain down to 1 × 1, each the mean of 2 × 2 texels of the level above
/// (an odd last row or column is averaged with itself). Some shipped textures (`colormap_rgb_cityemissivemask_a.dds`)
/// have no mip levels at all; without them a far camera shows them shimmering.
pub fn complete_chain(mut levels: Vec<dds::Image>) -> Vec<dds::Image> {
    while let Some(last) = levels.last() {
        if last.width <= 1 && last.height <= 1 || last.pixels.len() != last.width as usize * last.height as usize {
            break;
        }
        let (w, h) = ((last.width / 2).max(1), (last.height / 2).max(1));
        let at = |x: u32, y: u32| {
            let (x, y) = (x.min(last.width - 1), y.min(last.height - 1));
            last.pixels[y as usize * last.width as usize + x as usize]
        };
        let mut pixels = Vec::with_capacity(w as usize * h as usize);
        for y in 0..h {
            for x in 0..w {
                let quad = [at(2 * x, 2 * y), at(2 * x + 1, 2 * y), at(2 * x, 2 * y + 1), at(2 * x + 1, 2 * y + 1)];
                pixels.push(std::array::from_fn(|c| {
                    let sum: u32 = quad.iter().map(|p| u32::from(p[c])).sum();
                    ((sum + 2) / 4) as u8
                }));
            }
        }
        levels.push(dds::Image { width: w, height: h, pixels });
    }
    levels
}

/// How many leading levels form a mip chain: level n is `max(1, width >> n)` × `max(1, height >> n)` of level 0 and
/// holds one RGBA pixel per texel.
pub fn regular_chain_len(levels: &[dds::Image]) -> usize {
    let Some(first) = levels.first() else { return 0 };
    levels
        .iter()
        .enumerate()
        .take_while(|(n, l)| {
            let shift = u32::try_from(*n).unwrap_or(u32::MAX);
            let expect = |size: u32| size.checked_shr(shift).unwrap_or(0).max(1);
            l.width == expect(first.width)
                && l.height == expect(first.height)
                && l.pixels.len() == l.width as usize * l.height as usize
        })
        .count()
}

/// What [`paint`] found that it could not draw as intended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TerrainReport {
    /// Land pixels whose `terrain.bmp` index has no atlas tile, by index: drawn with the colour map only.
    pub untextured: std::collections::BTreeMap<u8, u64>,
    pub water_pixels: u64,
}

/// Power curves of the shader's `ToLinear` (2.2) and `ToGamma` (1 / 2.2, `standardfuncsgfx.fxh`) as lookup tables:
/// `powf` per channel and pixel would make painting the whole map several times slower.
struct Gamma {
    to_linear: Vec<f32>,
    to_gamma: Vec<f32>,
}

const GAMMA_STEPS: usize = 4096;

impl Gamma {
    fn new() -> Gamma {
        let table = |p: f32| (0..=GAMMA_STEPS).map(|i| (i as f32 / GAMMA_STEPS as f32).powf(p)).collect();
        Gamma { to_linear: table(2.2), to_gamma: table(1.0 / 2.2) }
    }

    fn look(table: &[f32], x: f32) -> f32 {
        let i = (x.clamp(0.0, 1.0) * GAMMA_STEPS as f32).round() as usize;
        table.get(i).copied().unwrap_or(1.0)
    }

    fn linear(&self, gamma: f32) -> f32 {
        Gamma::look(&self.to_linear, gamma)
    }

    fn byte(&self, linear: f32) -> u8 {
        (Gamma::look(&self.to_gamma, linear) * 255.0).round() as u8
    }
}

/// Bilinear sample of an image at a position given as a fraction of its size (0..1 across). It wraps around
/// east-west, as the map does (oracle M1), and is clamped at the top and bottom edges.
fn sample(img: &dds::Image, u: f32, v: f32) -> [f32; 4] {
    let width = img.width.max(1);
    // Texel space, shifted so that integer positions are texel centres; may be -0.5 at the left edge.
    let x = (u * width as f32 - 0.5).rem_euclid(width as f32);
    let y = (v * img.height as f32 - 0.5).clamp(0.0, img.height.saturating_sub(1) as f32);
    let (x0, y0) = ((x.floor() as u32).min(width - 1), y.floor() as u32);
    let (x1, y1) = ((x0 + 1) % width, (y0 + 1).min(img.height.saturating_sub(1)));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let p = |x, y| img.get(x, y).unwrap_or([0, 0, 0, 255]).map(f32::from);
    let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x0, y1), p(x1, y1));
    std::array::from_fn(|i| {
        let top = a[i] + (b[i] - a[i]) * fx;
        let bottom = c[i] + (d[i] - c[i]) * fx;
        (top + (bottom - top) * fy) / 255.0
    })
}

/// The shader's overlay blend on gamma values (`GetOverlay`, `standardfuncsgfx.fxh`), without the final mix.
fn overlay(base: f32, over: f32) -> f32 {
    if over < 0.5 { 2.0 * over * base } else { 1.0 - 2.0 * (1.0 - over) * (1.0 - base) }
}

/// Paints the terrain view at the size of the terrain layer.
///
/// **Guesses** (`docs/CANON.md`, "Map rendering"): texture values are treated as gamma-encoded (power 2.2); the
/// shader's `MAP_POW2` scale factors are 1; the underwater pass tints with `colormap_water_0.dds`; reflections,
/// waves, snow, mud, shadows, fog and the day-night cycle are left out.
pub fn paint(inputs: &TerrainInputs, style: &TerrainStyle) -> (Raster<[u8; 4]>, TerrainReport) {
    use rayon::prelude::*;
    let gamma = Gamma::new();
    let (w, h) = (inputs.terrain.width(), inputs.terrain.height());
    // Rows are independent; they are painted in parallel and joined in order.
    let rows: Vec<(Vec<[u8; 4]>, TerrainReport)> = (0..h)
        .into_par_iter()
        .map(|y| {
            let mut report = TerrainReport::default();
            let row = (0..w).map(|x| pixel(inputs, style, &gamma, x, y, &mut report)).collect();
            (row, report)
        })
        .collect();
    let mut report = TerrainReport::default();
    let mut pixels = Vec::with_capacity(w as usize * h as usize);
    for (row, r) in rows {
        pixels.extend(row);
        report.water_pixels += r.water_pixels;
        for (index, n) in r.untextured {
            *report.untextured.entry(index).or_insert(0) += n;
        }
    }
    let image = Raster::from_vec(w, h, pixels).unwrap_or_else(|| Raster::from_fn(0, 0, |_, _| [0; 4]));
    (image, report)
}

fn pixel(
    inputs: &TerrainInputs,
    style: &TerrainStyle,
    gamma: &Gamma,
    x: u32,
    y: u32,
    report: &mut TerrainReport,
) -> [u8; 4] {
    let (w, h) = (inputs.terrain.width(), inputs.terrain.height());
    let tile_px = (h / TERRAIN_TILE_FREQ).max(1);
    let u = (x as f32 + 0.5) / w as f32;
    let v = (y as f32 + 0.5) / h as f32;
    let height = f32::from(inputs.heights.get(x, y).copied().unwrap_or(0));

    if height < WATER_LEVEL {
        report.water_pixels += 1;
        let tint = sample(&inputs.water_colormap, u, v);
        let floor =
            inputs.underwater.get(x % UNDERWATER_TILE_PIXELS, y % UNDERWATER_TILE_PIXELS).unwrap_or([0, 0, 0, 255]);
        let alpha =
            ((height / HEIGHT_PER_UNIT - UNDERWATER_FADE.0) / (UNDERWATER_FADE.1 - UNDERWATER_FADE.0)).clamp(0.0, 1.0);
        let rgb: [u8; 3] = std::array::from_fn(|i| {
            let t = gamma.linear(tint[i]) * WATER_COLOR_LIGHTNESS;
            let f = gamma.linear(f32::from(floor[i]) / 255.0);
            gamma.byte(t + (f - t) * alpha)
        });
        return [rgb[0], rgb[1], rgb[2], 255];
    }

    let index = inputs.terrain.get(x, y).copied().unwrap_or(0);
    let base: [f32; 3] = match inputs.tile_of_index[usize::from(index)] {
        Some(tile) => {
            let (tu, tv) = (tile % ATLAS_TILES, tile / ATLAS_TILES);
            let t = inputs
                .atlas
                .get(tu * tile_px + x % tile_px, tv * tile_px + y % tile_px)
                .unwrap_or([128, 128, 128, 255]);
            std::array::from_fn(|i| f32::from(t[i]) / 255.0)
        }
        None => {
            *report.untextured.entry(index).or_insert(0) += 1;
            [0.5; 3]
        }
    };
    let tint = sample(&inputs.colormap, u, v);
    let sun = normalize(style.sun);
    let n = normal_at(&inputs.normals, u, v);
    let shade = 1.0 + style.relief * (dot(n, sun) - sun[1]);
    let rgb: [u8; 3] = std::array::from_fn(|i| {
        let b = gamma.linear(base[i]);
        let m = gamma.linear(overlay(base[i], tint[i]));
        gamma.byte((b + (m - b) * COLORMAP_OVERLAY_STRENGTH) * shade)
    });
    [rgb[0], rgb[1], rgb[2], 255]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = dot(v, v).sqrt();
    if len > 0.0 { v.map(|c| c / len) } else { [0.0, 1.0, 0.0] }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Normal at a map position from `world_normal.bmp`, as (east, up, north).
///
/// From `pdxmap.shader` (`tex2D( HeightNormal, ... ).rbg - 0.5`): red is east-west, blue is up, green is
/// north-south. **Guess:** green grows towards the north (the shader's world z), and image rows run north to south.
fn normal_at(normals: &Raster<[u8; 3]>, u: f32, v: f32) -> [f32; 3] {
    let x = ((u * normals.width() as f32) as u32).min(normals.width().saturating_sub(1));
    let y = ((v * normals.height() as f32) as u32).min(normals.height().saturating_sub(1));
    let [r, g, b] = normals.get(x, y).copied().unwrap_or([128, 128, 255]);
    let c = |c: u8| f32::from(c) / 255.0 - 0.5;
    normalize([c(r), c(b), c(g)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_levels_are_averaged() {
        let base = dds::Image { width: 3, height: 2, pixels: vec![[0; 4], [4; 4], [8; 4], [12; 4], [16; 4], [20; 4]] };
        let chain = complete_chain(vec![base]);
        let sizes: Vec<(u32, u32)> = chain.iter().map(|l| (l.width, l.height)).collect();
        assert_eq!(sizes, vec![(3, 2), (1, 1)]);
        assert_eq!(chain[1].pixels, vec![[8; 4]], "mean of 0, 4, 12, 16");
        assert_eq!(regular_chain_len(&chain), 2);
        assert_eq!(complete_chain(Vec::new()).len(), 0);
    }

    #[test]
    fn mip_chains_must_halve() {
        let img = |w: u32, h: u32| dds::Image { width: w, height: h, pixels: vec![[0; 4]; (w * h) as usize] };
        assert_eq!(regular_chain_len(&[img(4, 2), img(2, 1), img(1, 1)]), 3);
        assert_eq!(regular_chain_len(&[img(4, 2), img(2, 1), img(1, 1), img(1, 1)]), 4, "1 × 1 repeats at the end");
        assert_eq!(regular_chain_len(&[img(4, 4), img(3, 2), img(1, 1)]), 1);
        assert_eq!(regular_chain_len(&[]), 0);
        let short = dds::Image { width: 2, height: 2, pixels: vec![[0; 4]; 3] };
        assert_eq!(regular_chain_len(&[img(4, 4), short]), 1, "pixel count must match");
    }

    #[test]
    fn sampling_wraps_east_west_and_clamps_north_south() {
        // Two texels across: black, white; one row.
        let img = dds::Image { width: 2, height: 1, pixels: vec![[0, 0, 0, 255], [255, 255, 255, 255]] };
        let red = |u: f32, v: f32| sample(&img, u, v)[0];
        assert_eq!(red(0.25, 0.5), 0.0, "centre of the first texel");
        assert_eq!(red(0.75, 0.5), 1.0, "centre of the last texel");
        // The left and right edges lie halfway between the last texel and the first: a mix of both.
        assert_eq!(red(0.0, 0.5), 0.5);
        assert_eq!(red(1.0, 0.5), 0.5);
        assert_eq!(red(0.125, 0.5), 0.25);
        // North-south there is no wrap.
        assert_eq!(red(0.25, -3.0), 0.0);
        assert_eq!(red(0.25, 3.0), 0.0);
    }
}
