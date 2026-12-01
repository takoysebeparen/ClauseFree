//! DirectDraw Surface (`.dds`) decoder for the game's textures.
//!
//! Written from the public format description (the `DDS_HEADER` / `DDS_PIXELFORMAT` layout and the BC1 / BC3 block
//! formats as published for Direct3D). Supported: `DXT1` (BC1), `DXT5` (BC3), and uncompressed 16-, 24- or 32-bit
//! pixels described by bit masks, with all mip levels of a 2D texture. Cube maps, volume textures and the `DX10`
//! extended header are reported as unsupported. Every size is checked against the file length before reading, so
//! malformed files give an error, never a panic.
//!
//! Interpolated colours of the block formats are rounded to the nearest integer. Decoders differ in this by at most
//! one step of 255; the original game's GPU does its own rounding.

use std::fmt;

/// Pixel format of the stored data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// BC1: 8 bytes per 4 × 4 block, colour with optional 1-bit transparency.
    Dxt1,
    /// BC3: 16 bytes per 4 × 4 block, interpolated alpha plus a BC1 colour block.
    Dxt5,
    /// Uncompressed, `bits` per pixel, channels given by masks (`a == 0`: no alpha, read as opaque).
    Masked { bits: u32, r: u32, g: u32, b: u32, a: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DdsError {
    /// The file ends before `needed` bytes.
    Truncated {
        needed: u64,
        len: u64,
    },
    NotDds,
    BadHeaderSize(u32),
    /// Zero width or height.
    BadSize {
        width: u32,
        height: u32,
    },
    UnsupportedFourCc([u8; 4]),
    /// A pixel format that is neither a known FourCC nor masked RGB(A) of 16, 24 or 32 bits.
    UnsupportedPixelFormat {
        flags: u32,
        bits: u32,
    },
    CubeMap,
    Volume,
    /// A mip level past the last one.
    NoSuchLevel {
        level: u32,
        levels: u32,
    },
}

impl fmt::Display for DdsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DdsError::Truncated { needed, len } => write!(f, "file is {len} bytes, needs at least {needed}"),
            DdsError::NotDds => write!(f, "not a DDS file (no 'DDS ' signature)"),
            DdsError::BadHeaderSize(s) => write!(f, "DDS header size {s}, expected 124"),
            DdsError::BadSize { width, height } => write!(f, "bad texture size {width} x {height}"),
            DdsError::UnsupportedFourCc(c) => write!(f, "unsupported compression {:?}", String::from_utf8_lossy(c)),
            DdsError::UnsupportedPixelFormat { flags, bits } => {
                write!(f, "unsupported pixel format (flags {flags:#x}, {bits} bits)")
            }
            DdsError::CubeMap => write!(f, "cube maps are not supported"),
            DdsError::Volume => write!(f, "volume textures are not supported"),
            DdsError::NoSuchLevel { level, levels } => write!(f, "mip level {level} requested, file has {levels}"),
        }
    }
}

impl std::error::Error for DdsError {}

/// One decoded image, RGBA 8 bits per channel, rows from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[u8; 4]>,
}

impl Image {
    /// The pixel at `(x, y)`, or `None` outside.
    pub fn get(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.pixels.get(y as usize * self.width as usize + x as usize).copied()
    }
}

/// A parsed DDS file: header facts and the location of every mip level.
#[derive(Debug, Clone)]
pub struct Dds<'a> {
    pub width: u32,
    pub height: u32,
    pub format: Format,
    /// Byte range of each mip level, largest first.
    levels: Vec<(usize, usize)>,
    bytes: &'a [u8],
}

const MAGIC: &[u8; 4] = b"DDS ";
const HEADER_SIZE: u32 = 124;
const DATA_START: u64 = 4 + HEADER_SIZE as u64;
// DDS_PIXELFORMAT flags.
const DDPF_ALPHAPIXELS: u32 = 0x1;
const DDPF_FOURCC: u32 = 0x4;
const DDPF_RGB: u32 = 0x40;
// DDS_HEADER caps2.
const DDSCAPS2_CUBEMAP: u32 = 0x200;
const DDSCAPS2_VOLUME: u32 = 0x20_0000;

fn need(bytes: &[u8], end: u64) -> Result<(), DdsError> {
    let len = bytes.len() as u64;
    if len < end { Err(DdsError::Truncated { needed: end, len }) } else { Ok(()) }
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, DdsError> {
    need(bytes, at as u64 + 4)?;
    Ok(u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]))
}

/// Bytes of one level of `width × height` in `format`.
fn level_len(format: Format, width: u32, height: u32) -> u64 {
    let (w, h) = (u64::from(width.max(1)), u64::from(height.max(1)));
    match format {
        Format::Dxt1 => w.div_ceil(4).saturating_mul(h.div_ceil(4)).saturating_mul(8),
        Format::Dxt5 => w.div_ceil(4).saturating_mul(h.div_ceil(4)).saturating_mul(16),
        Format::Masked { bits, .. } => w.saturating_mul(h).saturating_mul(u64::from(bits / 8)),
    }
}

impl<'a> Dds<'a> {
    /// Reads the header and locates the mip levels. The pixel data is decoded later, level by level.
    pub fn parse(bytes: &'a [u8]) -> Result<Dds<'a>, DdsError> {
        need(bytes, DATA_START)?;
        if &bytes[0..4] != MAGIC {
            return Err(DdsError::NotDds);
        }
        let header_size = u32_at(bytes, 4)?;
        if header_size != HEADER_SIZE {
            return Err(DdsError::BadHeaderSize(header_size));
        }
        let height = u32_at(bytes, 12)?;
        let width = u32_at(bytes, 16)?;
        let mip_count = u32_at(bytes, 28)?;
        let pf_flags = u32_at(bytes, 80)?;
        let four_cc = [bytes[84], bytes[85], bytes[86], bytes[87]];
        let bits = u32_at(bytes, 88)?;
        let masks = [u32_at(bytes, 92)?, u32_at(bytes, 96)?, u32_at(bytes, 100)?, u32_at(bytes, 104)?];
        let caps2 = u32_at(bytes, 112)?;

        if width == 0 || height == 0 {
            return Err(DdsError::BadSize { width, height });
        }
        if caps2 & DDSCAPS2_CUBEMAP != 0 {
            return Err(DdsError::CubeMap);
        }
        if caps2 & DDSCAPS2_VOLUME != 0 {
            return Err(DdsError::Volume);
        }
        let format = if pf_flags & DDPF_FOURCC != 0 {
            match &four_cc {
                b"DXT1" => Format::Dxt1,
                b"DXT5" => Format::Dxt5,
                _ => return Err(DdsError::UnsupportedFourCc(four_cc)),
            }
        } else if pf_flags & DDPF_RGB != 0 && matches!(bits, 16 | 24 | 32) {
            let a = if pf_flags & DDPF_ALPHAPIXELS != 0 { masks[3] } else { 0 };
            Format::Masked { bits, r: masks[0], g: masks[1], b: masks[2], a }
        } else {
            return Err(DdsError::UnsupportedPixelFormat { flags: pf_flags, bits });
        };

        // 0 or 1 both mean a single level. A level count beyond what halving allows is cut there.
        let max_levels = 32 - width.max(height).leading_zeros();
        let count = mip_count.clamp(1, max_levels);
        let mut levels = Vec::with_capacity(count as usize);
        let mut at = DATA_START;
        for i in 0..count {
            let len = level_len(format, width >> i, height >> i);
            let end = at.saturating_add(len);
            if i == 0 {
                need(bytes, end)?;
            } else if (bytes.len() as u64) < end {
                // Some files declare more levels than they contain; keep the complete ones.
                break;
            }
            levels.push((at as usize, end as usize));
            at = end;
        }
        Ok(Dds { width, height, format, levels, bytes })
    }

    /// Number of complete mip levels in the file (at least 1).
    pub fn levels(&self) -> u32 {
        self.levels.len() as u32
    }

    /// Size of mip level `level`.
    pub fn level_size(&self, level: u32) -> (u32, u32) {
        ((self.width >> level).max(1), (self.height >> level).max(1))
    }

    /// Decodes mip level `level` (0 = full size) to RGBA.
    pub fn decode(&self, level: u32) -> Result<Image, DdsError> {
        let &(start, end) =
            self.levels.get(level as usize).ok_or(DdsError::NoSuchLevel { level, levels: self.levels() })?;
        let data = &self.bytes[start..end];
        let (w, h) = self.level_size(level);
        let pixels = match self.format {
            Format::Dxt1 => decode_blocks(data, w, h, 8, |b| decode_bc1(b, true)),
            Format::Dxt5 => decode_blocks(data, w, h, 16, decode_bc3),
            Format::Masked { bits, r, g, b, a } => decode_masked(data, w, h, bits, [r, g, b, a]),
        };
        Ok(Image { width: w, height: h, pixels })
    }
}

/// Decodes a whole level of 4 × 4 blocks; `data` holds exactly the level (checked in `parse`).
fn decode_blocks(
    data: &[u8],
    w: u32,
    h: u32,
    block_bytes: usize,
    decode: impl Fn(&[u8]) -> [[u8; 4]; 16],
) -> Vec<[u8; 4]> {
    let (wu, hu) = (w as usize, h as usize);
    let blocks_x = wu.div_ceil(4);
    let mut out = vec![[0u8; 4]; wu * hu];
    for (i, block) in data.chunks_exact(block_bytes).enumerate() {
        let (bx, by) = (i % blocks_x, i / blocks_x);
        let texels = decode(block);
        for (j, texel) in texels.iter().enumerate() {
            let (x, y) = (bx * 4 + j % 4, by * 4 + j / 4);
            if x < wu && y < hu {
                out[y * wu + x] = *texel;
            }
        }
    }
    out
}

fn rgb565(c: u16) -> [u32; 3] {
    let r = u32::from(c >> 11) & 0x1f;
    let g = u32::from(c >> 5) & 0x3f;
    let b = u32::from(c) & 0x1f;
    [(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)]
}

/// Weighted mean `(wa·a + wb·b) / (wa + wb)`, rounded to nearest.
fn mix(a: u32, b: u32, wa: u32, wb: u32) -> u8 {
    let d = wa + wb;
    ((wa * a + wb * b + d / 2) / d) as u8
}

/// A BC1 colour block. `allow_transparent`: the three-colour mode (first colour not above the second) with
/// transparent black as the fourth entry; in BC3 the colour block is always read in four-colour mode.
fn decode_bc1(block: &[u8], allow_transparent: bool) -> [[u8; 4]; 16] {
    let c0 = u16::from_le_bytes([block[0], block[1]]);
    let c1 = u16::from_le_bytes([block[2], block[3]]);
    let (p, q) = (rgb565(c0), rgb565(c1));
    let opaque = |c: [u32; 3]| [c[0] as u8, c[1] as u8, c[2] as u8, 255];
    let palette = if c0 > c1 || !allow_transparent {
        [
            opaque(p),
            opaque(q),
            [mix(p[0], q[0], 2, 1), mix(p[1], q[1], 2, 1), mix(p[2], q[2], 2, 1), 255],
            [mix(p[0], q[0], 1, 2), mix(p[1], q[1], 1, 2), mix(p[2], q[2], 1, 2), 255],
        ]
    } else {
        [opaque(p), opaque(q), [mix(p[0], q[0], 1, 1), mix(p[1], q[1], 1, 1), mix(p[2], q[2], 1, 1), 255], [0, 0, 0, 0]]
    };
    let indices = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    std::array::from_fn(|i| palette[((indices >> (2 * i)) & 3) as usize])
}

fn decode_bc3(block: &[u8]) -> [[u8; 4]; 16] {
    let (a0, a1) = (u32::from(block[0]), u32::from(block[1]));
    let alphas: [u8; 8] = if a0 > a1 {
        [
            a0 as u8,
            a1 as u8,
            mix(a0, a1, 6, 1),
            mix(a0, a1, 5, 2),
            mix(a0, a1, 4, 3),
            mix(a0, a1, 3, 4),
            mix(a0, a1, 2, 5),
            mix(a0, a1, 1, 6),
        ]
    } else {
        [a0 as u8, a1 as u8, mix(a0, a1, 4, 1), mix(a0, a1, 3, 2), mix(a0, a1, 2, 3), mix(a0, a1, 1, 4), 0, 255]
    };
    let mut bits = 0u64;
    for (i, byte) in block[2..8].iter().enumerate() {
        bits |= u64::from(*byte) << (8 * i);
    }
    let mut texels = decode_bc1(&block[8..16], false);
    for (i, t) in texels.iter_mut().enumerate() {
        t[3] = alphas[((bits >> (3 * i)) & 7) as usize];
    }
    texels
}

/// One channel from a masked pixel value, scaled to 8 bits; `None` for an empty mask.
fn channel(value: u32, mask: u32) -> Option<u8> {
    if mask == 0 {
        return None;
    }
    let shift = mask.trailing_zeros();
    let width = (mask >> shift).trailing_ones();
    let max = (1u64 << width) - 1;
    let v = u64::from((value & mask) >> shift);
    Some(((v * 255 + max / 2) / max) as u8)
}

fn decode_masked(data: &[u8], w: u32, h: u32, bits: u32, masks: [u32; 4]) -> Vec<[u8; 4]> {
    let step = (bits / 8) as usize;
    let count = w as usize * h as usize;
    data.chunks_exact(step)
        .take(count)
        .map(|px| {
            let mut v = 0u32;
            for (i, b) in px.iter().enumerate() {
                v |= u32::from(*b) << (8 * i);
            }
            [
                channel(v, masks[0]).unwrap_or(0),
                channel(v, masks[1]).unwrap_or(0),
                channel(v, masks[2]).unwrap_or(0),
                channel(v, masks[3]).unwrap_or(255),
            ]
        })
        .collect()
}
