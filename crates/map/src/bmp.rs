//! Minimal Windows bitmap (`.bmp`) decoder for the map files.
//!
//! Only what the map uses is supported: uncompressed (`BI_RGB`) 24-bit colour and 8-bit palette images, with a
//! `BITMAPINFOHEADER` (40 bytes) or a later, larger header (V4: 108, V5: 124). 8-bit images keep their palette
//! **indices**, because the game gives meaning to the index (terrain, rivers, trees), not to the colour.
//!
//! The decoder never panics on malformed input: every size is checked against the file length before anything is
//! read or allocated, so a corrupt header cannot make it allocate more than the file could hold.

use std::fmt;

use crate::raster::Raster;

/// A decoded bitmap, rows top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bitmap {
    /// 24-bit colour, `[red, green, blue]` per pixel.
    Rgb(Raster<[u8; 3]>),
    /// 8-bit palette image: the index per pixel and the palette as `[red, green, blue]`.
    ///
    /// An index may point past the end of the palette; that is not an error here, because the index is the data.
    Indexed { indices: Raster<u8>, palette: Vec<[u8; 3]> },
}

impl Bitmap {
    pub fn width(&self) -> u32 {
        match self {
            Bitmap::Rgb(r) => r.width(),
            Bitmap::Indexed { indices, .. } => indices.width(),
        }
    }

    pub fn height(&self) -> u32 {
        match self {
            Bitmap::Rgb(r) => r.height(),
            Bitmap::Indexed { indices, .. } => indices.height(),
        }
    }

    pub fn bits_per_pixel(&self) -> u16 {
        match self {
            Bitmap::Rgb(_) => 24,
            Bitmap::Indexed { .. } => 8,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BmpError {
    /// The file ends before `needed` bytes.
    Truncated { needed: u64, len: u64 },
    /// The file does not start with `BM`.
    NotBitmap,
    /// Header size other than 40 or more (the old 12-byte OS/2 header is not supported).
    UnsupportedHeader(u32),
    /// Compression other than none (`BI_RGB`).
    UnsupportedCompression(u32),
    /// Bit depth other than 8 or 24.
    UnsupportedBitDepth(u16),
    /// Width or height is zero or negative width.
    BadSize { width: i32, height: i32 },
    /// Number of colour planes is not 1.
    BadPlanes(u16),
    /// The header says more than 256 palette colours for an 8-bit image.
    BadPaletteSize(u32),
    /// The pixel data starts inside the headers or the palette.
    BadPixelOffset(u32),
}

impl fmt::Display for BmpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BmpError::Truncated { needed, len } => write!(f, "file is {len} bytes, needs at least {needed}"),
            BmpError::NotBitmap => write!(f, "not a BMP file (no 'BM' signature)"),
            BmpError::UnsupportedHeader(size) => write!(f, "unsupported BMP header size {size}"),
            BmpError::UnsupportedCompression(c) => write!(f, "unsupported BMP compression {c} (only uncompressed)"),
            BmpError::UnsupportedBitDepth(b) => write!(f, "unsupported bit depth {b} (only 8 and 24)"),
            BmpError::BadSize { width, height } => write!(f, "bad image size {width} x {height}"),
            BmpError::BadPlanes(p) => write!(f, "bad number of colour planes {p}"),
            BmpError::BadPaletteSize(n) => write!(f, "bad palette size {n}"),
            BmpError::BadPixelOffset(o) => write!(f, "pixel data offset {o} overlaps the headers"),
        }
    }
}

impl std::error::Error for BmpError {}

const FILE_HEADER_LEN: u64 = 14;
const INFO_HEADER_LEN: u32 = 40;
const BI_RGB: u32 = 0;

fn need(bytes: &[u8], end: u64) -> Result<(), BmpError> {
    let len = bytes.len() as u64;
    if len < end { Err(BmpError::Truncated { needed: end, len }) } else { Ok(()) }
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16, BmpError> {
    need(bytes, at as u64 + 2)?;
    Ok(u16::from_le_bytes([bytes[at], bytes[at + 1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, BmpError> {
    need(bytes, at as u64 + 4)?;
    Ok(u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]))
}

fn i32_at(bytes: &[u8], at: usize) -> Result<i32, BmpError> {
    Ok(u32_at(bytes, at)? as i32)
}

/// Decodes a whole `.bmp` file.
pub fn decode(bytes: &[u8]) -> Result<Bitmap, BmpError> {
    need(bytes, FILE_HEADER_LEN)?;
    if &bytes[0..2] != b"BM" {
        return Err(BmpError::NotBitmap);
    }
    let pixel_offset = u32_at(bytes, 10)?;
    let header_len = u32_at(bytes, 14)?;
    if header_len < INFO_HEADER_LEN {
        return Err(BmpError::UnsupportedHeader(header_len));
    }
    let headers_end = FILE_HEADER_LEN + u64::from(header_len);
    need(bytes, headers_end)?;

    let width = i32_at(bytes, 18)?;
    let raw_height = i32_at(bytes, 22)?;
    let planes = u16_at(bytes, 26)?;
    let bpp = u16_at(bytes, 28)?;
    let compression = u32_at(bytes, 30)?;
    let colors_used = u32_at(bytes, 46)?;

    if planes != 1 {
        return Err(BmpError::BadPlanes(planes));
    }
    if compression != BI_RGB {
        return Err(BmpError::UnsupportedCompression(compression));
    }
    // A negative height means rows are stored top to bottom. `i32::MIN` has no positive counterpart.
    if width <= 0 || raw_height == 0 || raw_height == i32::MIN {
        return Err(BmpError::BadSize { width, height: raw_height });
    }
    let top_down = raw_height < 0;
    let w = width as u32;
    let h = raw_height.unsigned_abs();

    let palette = match bpp {
        8 => {
            let count = if colors_used == 0 { 256 } else { colors_used };
            if count > 256 {
                return Err(BmpError::BadPaletteSize(colors_used));
            }
            let palette_end = headers_end + u64::from(count) * 4;
            need(bytes, palette_end)?;
            if u64::from(pixel_offset) < palette_end {
                return Err(BmpError::BadPixelOffset(pixel_offset));
            }
            let start = headers_end as usize;
            let palette: Vec<[u8; 3]> =
                bytes[start..palette_end as usize].as_chunks::<4>().0.iter().map(|[b, g, r, _]| [*r, *g, *b]).collect();
            Some(palette)
        }
        24 => {
            if u64::from(pixel_offset) < headers_end {
                return Err(BmpError::BadPixelOffset(pixel_offset));
            }
            None
        }
        other => return Err(BmpError::UnsupportedBitDepth(other)),
    };

    // Rows are padded to a multiple of 4 bytes.
    let row_bytes = u64::from(w) * u64::from(bpp) / 8;
    let stride = (u64::from(w) * u64::from(bpp)).div_ceil(32) * 4;
    let data_end = u64::from(pixel_offset).saturating_add(stride.saturating_mul(u64::from(h)));
    need(bytes, data_end)?;
    // From here every offset is below `data_end <= bytes.len()`, so it fits in `usize`.
    let row_bytes = row_bytes as usize;
    let stride = stride as usize;
    let offset = pixel_offset as usize;
    let (wu, hu) = (w as usize, h as usize);

    let stored_row = |y: usize| -> &[u8] {
        let file_row = if top_down { y } else { hu - 1 - y };
        let start = offset + file_row * stride;
        &bytes[start..start + row_bytes]
    };

    match palette {
        Some(palette) => {
            let mut data = Vec::with_capacity(wu * hu);
            for y in 0..hu {
                data.extend_from_slice(stored_row(y));
            }
            let indices = Raster::from_vec(w, h, data).ok_or(BmpError::BadSize { width, height: raw_height })?;
            Ok(Bitmap::Indexed { indices, palette })
        }
        None => {
            let mut data = Vec::with_capacity(wu * hu);
            for y in 0..hu {
                data.extend(stored_row(y).as_chunks::<3>().0.iter().map(|[b, g, r]| [*r, *g, *b]));
            }
            Ok(Bitmap::Rgb(Raster::from_vec(w, h, data).ok_or(BmpError::BadSize { width, height: raw_height })?))
        }
    }
}

/// Encodes a bitmap the way the game's files are stored (bottom-up, `BITMAPINFOHEADER`).
///
/// Used by tests to build synthetic maps; also handy for writing debug images.
pub fn encode(bitmap: &Bitmap) -> Vec<u8> {
    let (w, h) = (bitmap.width() as usize, bitmap.height() as usize);
    let bpp = bitmap.bits_per_pixel() as usize;
    let stride = (w * bpp).div_ceil(32) * 4;
    let palette_len = match bitmap {
        Bitmap::Rgb(_) => 0,
        Bitmap::Indexed { palette, .. } => palette.len() * 4,
    };
    let offset = 14 + 40 + palette_len;
    let mut out = Vec::with_capacity(offset + stride * h);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((offset + stride * h) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(offset as u32).to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(bpp as u16).to_le_bytes());
    out.extend_from_slice(&BI_RGB.to_le_bytes());
    out.extend_from_slice(&((stride * h) as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    let used = match bitmap {
        Bitmap::Rgb(_) => 0,
        Bitmap::Indexed { palette, .. } => palette.len() as u32,
    };
    out.extend_from_slice(&used.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    if let Bitmap::Indexed { palette, .. } = bitmap {
        for [r, g, b] in palette {
            out.extend_from_slice(&[*b, *g, *r, 0]);
        }
    }
    for y in (0..h).rev() {
        let start = out.len();
        match bitmap {
            Bitmap::Rgb(r) => {
                for [red, green, blue] in r.row(y as u32).unwrap_or(&[]) {
                    out.extend_from_slice(&[*blue, *green, *red]);
                }
            }
            Bitmap::Indexed { indices, .. } => out.extend_from_slice(indices.row(y as u32).unwrap_or(&[])),
        }
        out.resize(start + stride, 0);
    }
    out
}
