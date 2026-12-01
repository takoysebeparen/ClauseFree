//! Synthetic files for every format branch, and every `.dds` of the game's `map/terrain` when `HOI4_DIR` is set.

use dds::{Dds, DdsError, Format};

const DXT1: u32 = 0x4;
const RGB: u32 = 0x40;
const ALPHA: u32 = 0x1;

/// A file: header with the given pixel format, then `data`.
#[allow(clippy::too_many_arguments)]
fn file(
    width: u32,
    height: u32,
    mips: u32,
    pf_flags: u32,
    four_cc: &[u8; 4],
    bits: u32,
    masks: [u32; 4],
    caps2: u32,
    data: &[u8],
) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"DDS ");
    let mut h = [0u32; 31];
    h[0] = 124;
    h[1] = 0x1007;
    h[2] = height;
    h[3] = width;
    h[6] = mips;
    h[18] = 32; // pixel format size
    h[19] = pf_flags;
    h[20] = u32::from_le_bytes(*four_cc);
    h[21] = bits;
    h[22..26].copy_from_slice(&masks);
    h[27] = caps2;
    for v in h {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(data);
    b
}

fn dxt(width: u32, height: u32, mips: u32, four_cc: &[u8; 4], data: &[u8]) -> Vec<u8> {
    file(width, height, mips, DXT1, four_cc, 0, [0; 4], 0, data)
}

/// Indices 0, 1, 2, 3 repeated: texel i uses palette entry i % 4.
const RAMP: [u8; 4] = [0b1110_0100; 4];

fn bc1_block(c0: u16, c1: u16, indices: [u8; 4]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&c0.to_le_bytes());
    b.extend_from_slice(&c1.to_le_bytes());
    b.extend_from_slice(&indices);
    b
}

#[test]
fn bc1_four_colour_mode() {
    let bytes = dxt(4, 4, 1, b"DXT1", &bc1_block(0xF800, 0x001F, RAMP));
    let d = Dds::parse(&bytes).expect("parses");
    assert_eq!((d.width, d.height, d.format, d.levels()), (4, 4, Format::Dxt1, 1));
    let img = d.decode(0).expect("decodes");
    assert_eq!(&img.pixels[..4], &[[255, 0, 0, 255], [0, 0, 255, 255], [170, 0, 85, 255], [85, 0, 170, 255]]);
    assert_eq!(img.get(0, 3), Some([255, 0, 0, 255]));
    assert_eq!(img.get(4, 0), None);
}

#[test]
fn bc1_three_colour_mode_has_transparent_black() {
    let bytes = dxt(4, 4, 1, b"DXT1", &bc1_block(0x001F, 0xF800, RAMP));
    let img = Dds::parse(&bytes).and_then(|d| d.decode(0)).expect("decodes");
    assert_eq!(&img.pixels[..4], &[[0, 0, 255, 255], [255, 0, 0, 255], [128, 0, 128, 255], [0, 0, 0, 0]]);
}

#[test]
fn bc3_alpha_both_modes_and_colour_always_four_colour() {
    // Alpha 255 → 0 with eight steps: index i at texel i (3 bits each: 0..7, then 0..7).
    let mut idx = 0u64;
    for i in 0..16u64 {
        idx |= (i % 8) << (3 * i);
    }
    let mut block = vec![255, 0];
    block.extend_from_slice(&idx.to_le_bytes()[..6]);
    // Colour with c0 < c1, which in BC3 is still the four-colour palette.
    block.extend(bc1_block(0x001F, 0xF800, RAMP));
    let img = Dds::parse(&dxt(4, 4, 1, b"DXT5", &block)).and_then(|d| d.decode(0)).expect("decodes");
    let alpha: Vec<u8> = img.pixels[..8].iter().map(|p| p[3]).collect();
    assert_eq!(alpha, [255, 0, 219, 182, 146, 109, 73, 36]);
    // c0 = blue, c1 = red; the fourth entry is (c0 + 2 c1) / 3, alpha index 3.
    assert_eq!(img.pixels[3], [170, 0, 85, 182]);

    let mut block = vec![0, 255];
    block.extend_from_slice(&idx.to_le_bytes()[..6]);
    block.extend(bc1_block(0, 0, [0; 4]));
    let img = Dds::parse(&dxt(4, 4, 1, b"DXT5", &block)).and_then(|d| d.decode(0)).expect("decodes");
    let alpha: Vec<u8> = img.pixels[..8].iter().map(|p| p[3]).collect();
    assert_eq!(alpha, [0, 255, 51, 102, 153, 204, 0, 255]);
}

#[test]
fn masked_formats() {
    // 32-bit with the masks the game uses: bytes B, G, R, A.
    let bgra =
        file(2, 1, 1, RGB | ALPHA, &[0; 4], 32, [0xff0000, 0xff00, 0xff, 0xff00_0000], 0, &[1, 2, 3, 4, 5, 6, 7, 8]);
    let img = Dds::parse(&bgra).and_then(|d| d.decode(0)).expect("decodes");
    assert_eq!(img.pixels, vec![[3, 2, 1, 4], [7, 6, 5, 8]]);
    // Same masks without the alpha flag: opaque.
    let bgrx = file(2, 1, 1, RGB, &[0; 4], 32, [0xff0000, 0xff00, 0xff, 0xff00_0000], 0, &[1, 2, 3, 4, 5, 6, 7, 8]);
    let img = Dds::parse(&bgrx).and_then(|d| d.decode(0)).expect("decodes");
    assert_eq!(img.pixels, vec![[3, 2, 1, 255], [7, 6, 5, 255]]);
    // 16-bit 5:6:5: pure red, pure green.
    let rgb565 = file(2, 1, 1, RGB, &[0; 4], 16, [0xf800, 0x07e0, 0x001f, 0], 0, &[0x00, 0xf8, 0xe0, 0x07]);
    let img = Dds::parse(&rgb565).and_then(|d| d.decode(0)).expect("decodes");
    assert_eq!(img.pixels, vec![[255, 0, 0, 255], [0, 255, 0, 255]]);
}

#[test]
fn mip_levels_and_odd_sizes() {
    // 8 × 4 DXT1 with 4 levels: 2 blocks, then 1, 1, 1.
    let mut data = Vec::new();
    for c in [0xF800u16, 0x07E0, 0x001F, 0xFFFF, 0x0000] {
        data.extend(bc1_block(c, c, [0; 4]));
    }
    let bytes = dxt(8, 4, 4, b"DXT1", &data);
    let d = Dds::parse(&bytes).expect("parses");
    assert_eq!(d.levels(), 4);
    assert_eq!((d.level_size(1), d.level_size(2), d.level_size(3)), ((4, 2), (2, 1), (1, 1)));
    assert_eq!(d.decode(0).expect("level 0").get(4, 0), Some([0, 255, 0, 255]));
    assert_eq!(d.decode(1).expect("level 1").pixels, vec![[0, 0, 255, 255]; 8]);
    assert_eq!(d.decode(3).expect("level 3").pixels, vec![[0, 0, 0, 255]]);
    assert_eq!(d.decode(4), Err(DdsError::NoSuchLevel { level: 4, levels: 4 }));

    // More levels declared than present: the complete ones are kept.
    let short = dxt(8, 4, 4, b"DXT1", &data[..24]);
    assert_eq!(Dds::parse(&short).expect("parses").levels(), 2);
    // 0 levels declared means one; more than halving allows is cut.
    assert_eq!(Dds::parse(&dxt(8, 4, 0, b"DXT1", &data)).expect("parses").levels(), 1);
    assert_eq!(Dds::parse(&dxt(8, 4, 99, b"DXT1", &data)).expect("parses").levels(), 4);

    // 5 × 3 is two blocks wide; the decoder clips.
    let img = Dds::parse(&dxt(5, 3, 1, b"DXT1", &data[..16])).and_then(|d| d.decode(0)).expect("decodes");
    assert_eq!((img.width, img.height, img.pixels.len()), (5, 3, 15));
    assert_eq!(img.get(4, 2), Some([0, 255, 0, 255]));
}

#[test]
fn unsupported_and_malformed() {
    let block = bc1_block(0, 0, [0; 4]);
    assert_eq!(Dds::parse(b"DDS").err(), Some(DdsError::Truncated { needed: 128, len: 3 }));
    let mut bad = dxt(4, 4, 1, b"DXT1", &block);
    bad[0] = b'X';
    assert_eq!(Dds::parse(&bad).err(), Some(DdsError::NotDds));
    let mut bad = dxt(4, 4, 1, b"DXT1", &block);
    bad[4] = 100;
    assert_eq!(Dds::parse(&bad).err(), Some(DdsError::BadHeaderSize(100)));
    assert_eq!(Dds::parse(&dxt(0, 4, 1, b"DXT1", &block)).err(), Some(DdsError::BadSize { width: 0, height: 4 }));
    assert_eq!(Dds::parse(&dxt(4, 4, 1, b"DXT3", &block)).err(), Some(DdsError::UnsupportedFourCc(*b"DXT3")));
    assert_eq!(Dds::parse(&dxt(4, 4, 1, b"DX10", &block)).err(), Some(DdsError::UnsupportedFourCc(*b"DX10")));
    let cube = file(4, 4, 1, DXT1, b"DXT1", 0, [0; 4], 0xfe00, &block);
    assert_eq!(Dds::parse(&cube).err(), Some(DdsError::CubeMap));
    let eight = file(4, 4, 1, RGB, &[0; 4], 8, [0xff, 0, 0, 0], 0, &[0; 16]);
    assert_eq!(Dds::parse(&eight).err(), Some(DdsError::UnsupportedPixelFormat { flags: RGB, bits: 8 }));
    // A huge size is refused by the length check, before anything is allocated.
    assert!(matches!(Dds::parse(&dxt(u32::MAX, u32::MAX, 1, b"DXT1", &block)), Err(DdsError::Truncated { .. })));
}

#[test]
fn every_truncation_is_an_error_not_a_panic() {
    let bytes = dxt(8, 4, 1, b"DXT5", &[7u8; 32]);
    for len in 0..bytes.len() {
        assert!(Dds::parse(&bytes[..len]).is_err(), "{len} bytes");
    }
}

/// Every texture in `map/terrain` parses and every level decodes, except the cube maps (reported as such).
#[test]
fn game_terrain_textures() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let folder = std::path::Path::new(&dir).join("map").join("terrain");
    let mut names: Vec<_> = std::fs::read_dir(&folder)
        .expect("map/terrain")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "dds"))
        .collect();
    names.sort();
    let mut cube = Vec::new();
    for path in &names {
        let bytes = std::fs::read(path).expect("read");
        match Dds::parse(&bytes) {
            Ok(d) => {
                for level in 0..d.levels() {
                    let img = d.decode(level).unwrap_or_else(|e| panic!("{}: level {level}: {e}", path.display()));
                    assert_eq!((img.width, img.height), d.level_size(level));
                }
            }
            Err(DdsError::CubeMap) => cube.push(path.file_name().map(|n| n.to_string_lossy().into_owned())),
            Err(e) => panic!("{}: {e}", path.display()),
        }
    }
    println!("{} textures decoded, cube maps skipped: {cube:?}", names.len() - cube.len());
    assert!(names.len() > cube.len());
}
