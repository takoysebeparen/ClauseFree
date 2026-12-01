//! Map rasters read from the game's bitmaps through the [`vfs::Vfs`]: province id per pixel and the borders between
//! provinces, height, graphical terrain index, rivers, trees and normals.
//!
//! Headless (no GPU), used by the renderer and, later, by the simulation. File names come from `map/default.map`
//! where it names them. Nothing here panics on malformed files: every problem is a [`MapError`].
//!
//! ```no_run
//! let vfs = vfs::Vfs::new(vfs::discover_game_layers(std::path::Path::new("/path/to/game")));
//! let mut report = data::Report::default();
//! let provinces = data::provinces::load(&vfs, &mut report);
//! let map = map::load_province_map(&vfs, &provinces).expect("provinces.bmp");
//! println!("{} x {}, {} borders", map.width(), map.height(), map.borders().len());
//! ```

pub mod bmp;
pub mod provinces;
pub mod raster;

use std::fmt;

use data::provinces::{Provinces, map_file};
use vfs::{Vfs, VfsError};

pub use bmp::{Bitmap, BmpError};
pub use provinces::{Border, NO_PROVINCE, PixelBox, ProvinceExtent, ProvinceMap, UnknownColor};
pub use raster::Raster;

#[derive(Debug)]
pub enum MapError {
    Vfs(VfsError),
    Bmp {
        path: String,
        error: BmpError,
    },
    /// The file decoded, but not with the bit depth this map layer needs.
    WrongFormat {
        path: String,
        expected_bits: u16,
        found_bits: u16,
    },
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MapError::Vfs(e) => write!(f, "{e}"),
            MapError::Bmp { path, error } => write!(f, "{path}: {error}"),
            MapError::WrongFormat { path, expected_bits, found_bits } => {
                write!(f, "{path}: expected a {expected_bits}-bit bitmap, found {found_bits}-bit")
            }
        }
    }
}

impl std::error::Error for MapError {}

impl From<VfsError> for MapError {
    fn from(e: VfsError) -> Self {
        MapError::Vfs(e)
    }
}

/// An 8-bit map layer: palette index per pixel, and the palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedLayer {
    pub indices: Raster<u8>,
    pub palette: Vec<[u8; 3]>,
}

/// The map bitmaps this crate reads, with the `default.map` key that names each one (if any) and the file used
/// when it does not say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapLayer {
    Provinces,
    Heightmap,
    Terrain,
    Rivers,
    Trees,
    /// Not named in `default.map`; the path is the one found in the installation.
    Cities,
    /// Not named in `default.map`; the path is the one found in the installation.
    Normals,
}

impl MapLayer {
    /// VFS path of this layer's bitmap.
    pub fn path(self, vfs: &Vfs) -> String {
        match self {
            MapLayer::Provinces => map_file(vfs, "provinces", "provinces.bmp"),
            MapLayer::Heightmap => map_file(vfs, "heightmap", "heightmap.bmp"),
            MapLayer::Terrain => map_file(vfs, "terrain", "terrain.bmp"),
            MapLayer::Rivers => map_file(vfs, "rivers", "rivers.bmp"),
            MapLayer::Trees => map_file(vfs, "tree_definition", "trees.bmp"),
            MapLayer::Cities => "map/cities.bmp".to_string(),
            MapLayer::Normals => "map/world_normal.bmp".to_string(),
        }
    }

    /// Bit depth the layer is stored in.
    pub fn bits(self) -> u16 {
        match self {
            MapLayer::Provinces | MapLayer::Normals => 24,
            _ => 8,
        }
    }
}

/// Reads and decodes any bitmap from the VFS.
pub fn load_bitmap(vfs: &Vfs, path: &str) -> Result<Bitmap, MapError> {
    let bytes = vfs.read(path)?;
    bmp::decode(&bytes).map_err(|error| MapError::Bmp { path: path.to_string(), error })
}

/// Reads a 24-bit layer ([`MapLayer::Provinces`], [`MapLayer::Normals`]).
pub fn load_rgb_layer(vfs: &Vfs, layer: MapLayer) -> Result<Raster<[u8; 3]>, MapError> {
    let path = layer.path(vfs);
    match load_bitmap(vfs, &path)? {
        Bitmap::Rgb(r) => Ok(r),
        other => Err(MapError::WrongFormat { path, expected_bits: 24, found_bits: other.bits_per_pixel() }),
    }
}

/// Reads an 8-bit layer (all layers except provinces and normals).
pub fn load_indexed_layer(vfs: &Vfs, layer: MapLayer) -> Result<IndexedLayer, MapError> {
    let path = layer.path(vfs);
    match load_bitmap(vfs, &path)? {
        Bitmap::Indexed { indices, palette } => Ok(IndexedLayer { indices, palette }),
        other => Err(MapError::WrongFormat { path, expected_bits: 8, found_bits: other.bits_per_pixel() }),
    }
}

/// Reads `provinces.bmp` and assigns every pixel to its province.
pub fn load_province_map(vfs: &Vfs, provinces: &Provinces) -> Result<ProvinceMap, MapError> {
    Ok(ProvinceMap::build(&load_rgb_layer(vfs, MapLayer::Provinces)?, provinces))
}
