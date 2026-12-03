//! The GPU map: a 2D material whose fragment shader (`map.wgsl`) draws the terrain, water, country colours and
//! border lines per screen pixel. The layers it reads are prepared on the CPU by `render` (headless, tested); this module only turns
//! them into textures and passes the numbers.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;
use bevy::sprite_render::Material2d;
use map::Raster;
use render::borders::{BorderProfile, BorderStyle, LineKind, PULSE_STEPS, SegmentGrid};
use render::straits::StraitStyle;
use render::terrain;

use crate::view::MapMode;

/// Numbers the shader uses; see `map.wgsl` for the meaning of each component.
#[derive(ShaderType, Debug, Clone, Copy, PartialEq)]
pub struct MapParams {
    pub map: Vec4,
    pub terrain: Vec4,
    pub water: Vec4,
    pub sun: Vec4,
    pub view: Vec4,
    pub borders: Vec4,
    pub lines: Vec4,
    pub straits: Vec4,
}

impl MapParams {
    /// Parameters for a map of `size` pixels, with the terrain constants of `render::terrain` and the look of `style`.
    pub fn new(size: (u32, u32), style: &terrain::TerrainStyle, mode: MapMode, fade: f32) -> MapParams {
        let period = (size.1 / terrain::TERRAIN_TILE_FREQ).max(1) as f32;
        let sun = Vec3::from_array(style.sun).normalize_or(Vec3::Y);
        MapParams {
            map: Vec4::new(size.0 as f32, size.1 as f32, period, terrain::ATLAS_TILES as f32),
            terrain: Vec4::new(
                terrain::COLORMAP_OVERLAY_STRENGTH,
                terrain::WATER_COLOR_LIGHTNESS,
                terrain::WATER_LEVEL,
                terrain::HEIGHT_PER_UNIT,
            ),
            water: Vec4::new(
                terrain::UNDERWATER_FADE.0,
                terrain::UNDERWATER_FADE.1,
                terrain::UNDERWATER_TILE_PIXELS as f32,
                style.relief,
            ),
            sun: sun.extend(0.0),
            view: Vec4::new(mode_index(mode), fade, 0.0, 0.0),
            borders: Vec4::ZERO,
            lines: Vec4::ZERO,
            straits: Vec4::ZERO,
        }
    }

    /// Turns the sea crossings on: quad width in map pixels and how many crossings the buffer holds.
    pub fn set_straits(&mut self, style: &StraitStyle, count: usize) {
        self.straits = Vec4::new(style.width, count as f32, 0.0, 0.0);
    }

    /// Turns the border lines on: their width, and the size of the segment grid they are read from.
    pub fn set_borders(&mut self, style: &BorderStyle, grid: &SegmentGrid) {
        self.borders = Vec4::new(style.width, grid.cell as f32, grid.columns as f32, grid.rows as f32);
        self.lines.z = 1.0;
    }

    /// Opacity of the province and the state lines (they fade out as the camera rises).
    pub fn set_line_opacity(&mut self, province: f32, state: f32) {
        self.lines.x = province;
        self.lines.y = state;
    }

    /// The demilitarised pulse at `seconds` on the effects' clock, as a position among the pulse steps of
    /// [`profile_texture`] (`render::borders::pulse_step_position`).
    pub fn set_pulse(&mut self, seconds: f64) {
        let sine = render::borders::pulse_sine(seconds);
        self.lines.w = render::borders::pulse_step_position(sine) as f32;
    }

    pub fn set_mode(&mut self, mode: MapMode) {
        self.view.x = mode_index(mode);
    }

    pub fn set_fade(&mut self, fade: f32) {
        self.view.y = fade;
    }
}

fn mode_index(mode: MapMode) -> f32 {
    match mode {
        MapMode::Overlay => 0.0,
        MapMode::Terrain => 1.0,
        MapMode::Political => 2.0,
    }
}

/// The map material. Binding numbers match `map.wgsl`.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct MapMaterial {
    #[uniform(0)]
    pub params: MapParams,
    #[texture(1, sample_type = "u_int")]
    pub tiles: Handle<Image>,
    #[texture(2)]
    #[sampler(3)]
    pub heights: Handle<Image>,
    #[texture(4)]
    #[sampler(5)]
    pub normals: Handle<Image>,
    #[texture(6)]
    #[sampler(7)]
    pub atlas: Handle<Image>,
    #[texture(8)]
    #[sampler(9)]
    pub colormap: Handle<Image>,
    #[texture(10)]
    #[sampler(11)]
    pub water_colormap: Handle<Image>,
    #[texture(12)]
    #[sampler(13)]
    pub underwater: Handle<Image>,
    #[texture(14)]
    #[sampler(15)]
    pub owner: Handle<Image>,
    #[texture(16)]
    #[sampler(17)]
    pub depth: Handle<Image>,
    #[texture(18)]
    #[sampler(19)]
    pub political: Handle<Image>,
    /// Border segments, `[ax, ay, bx, by]` per segment (`render::borders::SegmentGrid`).
    #[storage(20, read_only)]
    pub segments: Handle<ShaderBuffer>,
    /// Where each grid cell's entries start (one more value at the end).
    #[storage(21, read_only)]
    pub cell_offsets: Handle<ShaderBuffer>,
    /// Per cell, `segment × 8 + line kind`.
    #[storage(22, read_only)]
    pub cell_entries: Handle<ShaderBuffer>,
    /// Running sums of the border textures' profiles across the line ([`profile_texture`]).
    #[texture(23, sample_type = "float", filterable = false)]
    pub profiles: Handle<Image>,
    /// Sea crossings, two values each (`render::straits::gpu_data`).
    #[storage(24, read_only)]
    pub straits: Handle<ShaderBuffer>,
    /// `map/terrain/strait.dds`, repeating both ways.
    #[texture(25)]
    #[sampler(26)]
    pub strait_texture: Handle<Image>,
}

/// Path of the shader embedded in the binary (`embedded_asset!` in `main.rs`).
pub fn shader_path() -> bevy::asset::AssetPath<'static> {
    bevy::asset::AssetPath::from_path_buf(bevy::asset::embedded_path!("map.wgsl")).with_source("embedded")
}

impl Material2d for MapMaterial {
    fn fragment_shader() -> ShaderRef {
        shader_path().into()
    }
}

/// How a texture is read: filtering, and whether it repeats east-west (the map wraps) and north-south.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sampling {
    pub linear: bool,
    pub repeat_x: bool,
    pub repeat_y: bool,
}

impl Sampling {
    /// A map-sized layer: wraps east-west, clamped north-south.
    pub const fn map(linear: bool) -> Sampling {
        Sampling { linear, repeat_x: true, repeat_y: false }
    }

    fn descriptor(self) -> ImageSamplerDescriptor {
        let filter = if self.linear { ImageFilterMode::Linear } else { ImageFilterMode::Nearest };
        let address = |repeat: bool| if repeat { ImageAddressMode::Repeat } else { ImageAddressMode::ClampToEdge };
        ImageSamplerDescriptor {
            address_mode_u: address(self.repeat_x),
            address_mode_v: address(self.repeat_y),
            mag_filter: filter,
            min_filter: filter,
            mipmap_filter: filter,
            ..default()
        }
    }
}

/// A 2D texture from tightly packed `levels` (largest first; each one the next mip level).
fn texture(size: (u32, u32), levels: Vec<Vec<u8>>, format: TextureFormat, sampling: Option<Sampling>) -> Image {
    let count = u32::try_from(levels.len()).unwrap_or(1).max(1);
    let mut image = Image::new_uninit(
        Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = count;
    image.data = Some(levels.concat());
    if let Some(s) = sampling {
        image.sampler = ImageSampler::Descriptor(s.descriptor());
    }
    image
}

/// RGBA texture from a raster (one level).
pub fn rgba_raster(raster: &Raster<[u8; 4]>, sampling: Sampling) -> Image {
    let bytes = raster.as_slice().iter().flatten().copied().collect();
    texture((raster.width(), raster.height()), vec![bytes], TextureFormat::Rgba8Unorm, Some(sampling))
}

/// RGBA texture from an RGB raster (alpha 255).
pub fn rgb_raster(raster: &Raster<[u8; 3]>, sampling: Sampling) -> Image {
    let bytes = raster.as_slice().iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    texture((raster.width(), raster.height()), vec![bytes], TextureFormat::Rgba8Unorm, Some(sampling))
}

/// One-channel texture read as 0..1.
pub fn r8_raster(raster: &Raster<u8>, sampling: Sampling) -> Image {
    texture((raster.width(), raster.height()), vec![raster.as_slice().to_vec()], TextureFormat::R8Unorm, Some(sampling))
}

/// One-channel texture read as integers (`textureLoad`, no sampler).
pub fn r8_uint_raster(raster: &Raster<u8>) -> Image {
    texture((raster.width(), raster.height()), vec![raster.as_slice().to_vec()], TextureFormat::R8Uint, None)
}

/// RGBA texture with all levels of a mip chain (`render::terrain::TerrainTextures`).
pub fn mip_chain(levels: &[dds::Image], sampling: Sampling) -> Image {
    let size = levels.first().map_or((1, 1), |l| (l.width, l.height));
    let data: Vec<Vec<u8>> = if levels.is_empty() {
        vec![vec![0; 4]]
    } else {
        levels.iter().map(|l| l.pixels.iter().flatten().copied().collect()).collect()
    };
    texture(size, data, TextureFormat::Rgba8Unorm, Some(sampling))
}

/// The border segment grid as the three storage buffers of [`MapMaterial`] (segments, cell offsets, cell entries).
/// An empty list gets one zero value: a binding cannot be empty. The shader reads none of it unless the lines are
/// turned on ([`MapParams::set_borders`]).
pub fn grid_buffers(grid: Option<&SegmentGrid>) -> [ShaderBuffer; 3] {
    let usage = RenderAssetUsages::RENDER_WORLD;
    let (segments, offsets, entries) = match grid {
        Some(g) => (g.segments.clone(), g.offsets.clone(), g.entries.clone()),
        None => (Vec::new(), Vec::new(), Vec::new()),
    };
    let or_zero = |v: Vec<u32>| if v.is_empty() { vec![0] } else { v };
    let segments = if segments.is_empty() { vec![[0.0f32; 4]] } else { segments };
    [
        ShaderBuffer::new(segments, usage),
        ShaderBuffer::new(or_zero(offsets), usage),
        ShaderBuffer::new(or_zero(entries), usage),
    ]
}

/// The sea crossings as a storage buffer (one zero value when there are none: a binding cannot be empty).
pub fn strait_buffer(data: &[[f32; 4]]) -> ShaderBuffer {
    let values = if data.is_empty() { vec![[0.0f32; 4]] } else { data.to_vec() };
    ShaderBuffer::new(values, RenderAssetUsages::RENDER_WORLD)
}

/// The running sums of the border profiles (`BorderProfile::cumulative`), one row per line kind in the order of
/// `LineKind::ALL`, then, when `pulse` holds them all (`render::borders::load_pulse_profiles`), [`PULSE_STEPS`] rows
/// per highlighted kind; as 32-bit floats read with `textureLoad`. Missing profiles are rows of zeros (no line);
/// pulse rows of the wrong count are left out (the window then draws the highlight at the pulse's mean).
pub fn profile_texture(profiles: &[BorderProfile], pulse: &[BorderProfile]) -> Image {
    let width = render::borders::PROFILE_SAMPLES + 1;
    let highlighted = LineKind::ALL.iter().filter(|k| k.demilitarized()).count();
    let pulse = if pulse.len() == highlighted * PULSE_STEPS { pulse } else { &[] };
    let rows = LineKind::ALL.len() + pulse.len();
    let mut bytes = Vec::with_capacity(width * rows * 16);
    for row in 0..rows {
        let profile = if row < LineKind::ALL.len() { profiles.get(row) } else { pulse.get(row - LineKind::ALL.len()) };
        let sums = profile.map(BorderProfile::cumulative).unwrap_or_default();
        for i in 0..width {
            let value = sums.get(i).copied().unwrap_or([0.0; 4]);
            bytes.extend(value.iter().flat_map(|v| v.to_le_bytes()));
        }
    }
    let size = (u32::try_from(width).unwrap_or(1), u32::try_from(rows).unwrap_or(1));
    texture(size, vec![bytes], TextureFormat::Rgba32Float, None)
}

/// A 1 × 1 stand-in for a layer that could not be loaded.
pub fn placeholder(format: TextureFormat) -> Image {
    let bytes = match format {
        TextureFormat::R8Uint => vec![u8::MAX],
        TextureFormat::R8Unorm => vec![0],
        _ => vec![0, 0, 0, 0],
    };
    texture((1, 1), vec![bytes], format, (format != TextureFormat::R8Uint).then_some(Sampling::map(false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_carry_the_documented_numbers() {
        let p = MapParams::new((5632, 2048), &terrain::TerrainStyle::default(), MapMode::Terrain, 0.6);
        assert_eq!(p.map, Vec4::new(5632.0, 2048.0, 16.0, 4.0), "tiles repeat every 2048 / 128 = 16 pixels");
        assert_eq!(p.terrain, Vec4::new(0.75, 0.5, 95.7, 10.0));
        assert_eq!(p.water.truncate(), Vec3::new(5.3, 13.0, 32.0));
        assert!((p.sun.truncate().length() - 1.0).abs() < 1e-6);
        assert_eq!(p.view.x, 1.0);
        let mut q = p;
        q.set_mode(MapMode::Political);
        q.set_fade(3.8);
        assert_eq!((q.view.x, q.view.y), (2.0, 3.8));
    }

    #[test]
    fn textures_hold_every_level() {
        let level = |w: u32, h: u32| dds::Image { width: w, height: h, pixels: vec![[1, 2, 3, 4]; (w * h) as usize] };
        let image = mip_chain(&[level(4, 2), level(2, 1), level(1, 1)], Sampling::map(true));
        assert_eq!(image.texture_descriptor.mip_level_count, 3);
        assert_eq!(image.data.as_ref().map(Vec::len), Some((8 + 2 + 1) * 4));
        let tiles = r8_uint_raster(&Raster::from_fn(3, 2, |x, _| x as u8));
        assert_eq!(tiles.texture_descriptor.format, TextureFormat::R8Uint);
        assert_eq!(tiles.data.as_deref(), Some(&[0, 1, 2, 0, 1, 2][..]));
        let empty = mip_chain(&[], Sampling::map(false));
        assert_eq!(empty.texture_descriptor.size.width, 1);
    }

    #[test]
    fn border_inputs() {
        let style = BorderStyle {
            width: 1.5,
            province_fade: (200.0, 300.0),
            state_fade: (400.0, 500.0),
            demilitarized: [1.0, 0.06, 0.0, 0.9],
        };
        let grid = SegmentGrid::build(&[], (5632, 2048));
        let mut p = MapParams::new((5632, 2048), &terrain::TerrainStyle::default(), MapMode::Overlay, 0.6);
        assert_eq!(p.lines.z, 0.0, "lines off until set");
        p.set_borders(&style, &grid);
        p.set_line_opacity(0.25, 1.0);
        assert_eq!(p.borders, Vec4::new(1.5, 8.0, 704.0, 256.0));
        assert_eq!(p.lines, Vec4::new(0.25, 1.0, 1.0, 0.0));

        let [segments, offsets, entries] = grid_buffers(Some(&grid));
        assert_eq!(segments.buffer_size(), 16, "one zero segment stands in for none");
        assert_eq!(offsets.buffer_size(), (704 * 256 + 1) * 4);
        assert_eq!(entries.buffer_size(), 4);

        let profile = BorderProfile { samples: vec![[0.0, 0.0, 0.0, 1.0]; render::borders::PROFILE_SAMPLES] };
        let image = profile_texture(std::slice::from_ref(&profile), &[]);
        assert_eq!(image.texture_descriptor.size.width, 257);
        assert_eq!(image.texture_descriptor.size.height, 8, "one row per line kind");
        let with_pulse = profile_texture(&[], &vec![profile.clone(); 2 * PULSE_STEPS]);
        assert_eq!(with_pulse.texture_descriptor.size.height, 8 + 2 * PULSE_STEPS as u32, "pulse steps follow");
        let wrong = profile_texture(&[], &[profile]);
        assert_eq!(wrong.texture_descriptor.size.height, 8, "an incomplete set of pulse steps is left out");
        // The pulse position: the sine's 0 is the middle step.
        p.set_pulse(0.0);
        assert_eq!(p.lines.w, (PULSE_STEPS / 2) as f32);
        p.set_pulse(std::f64::consts::PI / 5.0);
        assert!((p.lines.w - (PULSE_STEPS - 1) as f32).abs() < 1e-5, "the top of the pulse");
        let data = image.data.as_ref().map(Vec::len);
        assert_eq!(data, Some(257 * 8 * 16));
        // Last entry of the first row: alpha summed to 1.
        let bytes = image.data.as_deref().unwrap_or_default();
        let at = (256 * 16) + 12;
        assert_eq!(f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]), 1.0);
    }
}
