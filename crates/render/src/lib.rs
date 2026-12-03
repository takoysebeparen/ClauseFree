//! Map views built from the world state, without a GPU: the political map with its borders, the terrain, the
//! country colours over the terrain, and PNG export of any painted view (used by the automatic screenshot
//! comparison of `docs/M6_MAP.md`).
//!
//! The window that shows these views lives in the `app` crate (Bevy); this crate stays headless so that it can be
//! tested everywhere.

pub mod borders;
pub mod colors;
pub mod overlay;
pub mod political;
pub mod straits;
pub mod terrain;

use std::io::Write;

use map::Raster;

pub use political::{BorderKind, PoliticalLayout, PoliticalStyle, ProvinceClass, paint};

/// Encodes an RGBA raster as a PNG file into `out`.
pub fn write_png(image: &Raster<[u8; 4]>, out: impl Write) -> Result<(), png::EncodingError> {
    let mut encoder = png::Encoder::new(out, image.width(), image.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    let bytes: Vec<u8> = image.as_slice().iter().flatten().copied().collect();
    writer.write_image_data(&bytes)?;
    writer.finish()
}

/// Shrinks an RGBA raster by an integer `factor` (each output pixel is the mean of a `factor × factor` block; edge
/// blocks are partial). A factor of 0 or 1 returns a copy.
pub fn downscale(image: &Raster<[u8; 4]>, factor: u32) -> Raster<[u8; 4]> {
    if factor <= 1 {
        return image.clone();
    }
    let (w, h) = (image.width().div_ceil(factor), image.height().div_ceil(factor));
    Raster::from_fn(w, h, |ox, oy| {
        let mut sum = [0u64; 4];
        let mut n = 0u64;
        for y in oy * factor..(oy * factor + factor).min(image.height()) {
            for x in ox * factor..(ox * factor + factor).min(image.width()) {
                if let Some(p) = image.get(x, y) {
                    for (s, v) in sum.iter_mut().zip(p) {
                        *s += u64::from(*v);
                    }
                    n += 1;
                }
            }
        }
        sum.map(|s| (s / n.max(1)) as u8)
    })
}
