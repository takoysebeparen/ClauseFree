//! Synthetic bitmaps covering every decoder branch and the province grid.

use data::provinces::{ProvinceId, Provinces};
use data::report::Report;
use data::source::Source;
use map::bmp::{self, Bitmap, BmpError};
use map::{Border, PixelBox, ProvinceMap, Raster};

fn rgb(width: u32, height: u32, data: Vec<[u8; 3]>) -> Raster<[u8; 3]> {
    Raster::from_vec(width, height, data).expect("test raster size")
}

/// 5 × 3, so rows need padding (15 bytes → 16).
fn sample_rgb() -> Raster<[u8; 3]> {
    rgb(5, 3, (0u8..15).map(|i| [i, i.wrapping_mul(7), 255 - i]).collect())
}

fn sample_indexed() -> Bitmap {
    let indices = Raster::from_vec(3, 2, vec![0, 1, 2, 3, 4, 200]).expect("test raster size");
    Bitmap::Indexed { indices, palette: vec![[0, 0, 0], [10, 20, 30], [255, 0, 0]] }
}

#[test]
fn rgb_round_trip_with_row_padding() {
    let image = Bitmap::Rgb(sample_rgb());
    let bytes = bmp::encode(&image);
    assert_eq!(bytes.len(), 54 + 16 * 3);
    assert_eq!(bmp::decode(&bytes), Ok(image));
}

#[test]
fn indexed_round_trip_keeps_indices_past_the_palette() {
    let image = sample_indexed();
    let decoded = bmp::decode(&bmp::encode(&image)).expect("decodes");
    assert_eq!(decoded, image);
    let Bitmap::Indexed { indices, palette } = decoded else { panic!("8-bit image") };
    assert_eq!(indices.get(2, 1), Some(&200), "index 200 kept although the palette has 3 colours");
    assert_eq!(palette.len(), 3);
}

#[test]
fn rows_are_top_to_bottom() {
    let raster = sample_rgb();
    let bytes = bmp::encode(&Bitmap::Rgb(raster.clone()));
    // Stored bottom-up: the first stored row is the last image row. Pixel (0, 2) is value 10.
    assert_eq!(&bytes[54..57], &[255 - 10, 70, 10], "BGR of the bottom-left pixel first");
    let Ok(Bitmap::Rgb(back)) = bmp::decode(&bytes) else { panic!("24-bit") };
    assert_eq!(back.get(0, 0), Some(&[0, 0, 255]));
    assert_eq!(back.get(0, 2), Some(&[10, 70, 245]));
}

/// Same image stored top-down (negative height).
#[test]
fn negative_height_means_top_down() {
    let raster = sample_rgb();
    let mut bytes = bmp::encode(&Bitmap::Rgb(raster.clone()));
    bytes[22..26].copy_from_slice(&(-3i32).to_le_bytes());
    let rows: Vec<Vec<u8>> = bytes[54..].chunks(16).map(<[u8]>::to_vec).collect();
    let flipped: Vec<u8> = rows.into_iter().rev().flatten().collect();
    bytes.truncate(54);
    bytes.extend(flipped);
    assert_eq!(bmp::decode(&bytes), Ok(Bitmap::Rgb(raster)));
}

/// A V5 header (124 bytes) as in `trees.bmp`: the palette follows the longer header.
#[test]
fn larger_info_header_is_accepted() {
    let image = sample_indexed();
    let mut bytes = bmp::encode(&image);
    bytes[14..18].copy_from_slice(&124u32.to_le_bytes());
    bytes.splice(54..54, std::iter::repeat_n(0u8, 124 - 40));
    let offset = u32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]) + 84;
    bytes[10..14].copy_from_slice(&offset.to_le_bytes());
    assert_eq!(bmp::decode(&bytes), Ok(image));
}

#[test]
fn malformed_headers_are_errors() {
    let good = bmp::encode(&sample_indexed());
    let patch = |at: usize, value: &[u8]| {
        let mut b = good.clone();
        b[at..at + value.len()].copy_from_slice(value);
        bmp::decode(&b)
    };
    assert_eq!(patch(0, b"XX"), Err(BmpError::NotBitmap));
    assert_eq!(patch(14, &12u32.to_le_bytes()), Err(BmpError::UnsupportedHeader(12)));
    assert_eq!(patch(18, &0i32.to_le_bytes()), Err(BmpError::BadSize { width: 0, height: 2 }));
    assert_eq!(patch(18, &(-3i32).to_le_bytes()), Err(BmpError::BadSize { width: -3, height: 2 }));
    assert_eq!(patch(22, &0i32.to_le_bytes()), Err(BmpError::BadSize { width: 3, height: 0 }));
    assert_eq!(patch(22, &i32::MIN.to_le_bytes()), Err(BmpError::BadSize { width: 3, height: i32::MIN }));
    assert_eq!(patch(26, &2u16.to_le_bytes()), Err(BmpError::BadPlanes(2)));
    assert_eq!(patch(28, &32u16.to_le_bytes()), Err(BmpError::UnsupportedBitDepth(32)));
    assert_eq!(patch(30, &1u32.to_le_bytes()), Err(BmpError::UnsupportedCompression(1)));
    assert_eq!(patch(46, &257u32.to_le_bytes()), Err(BmpError::BadPaletteSize(257)));
    assert_eq!(patch(10, &54u32.to_le_bytes()), Err(BmpError::BadPixelOffset(54)));
    // A huge height must be refused by the length check, not by an allocation.
    assert!(matches!(patch(22, &i32::MAX.to_le_bytes()), Err(BmpError::Truncated { .. })));
}

#[test]
fn every_truncation_is_an_error_not_a_panic() {
    for image in [Bitmap::Rgb(sample_rgb()), sample_indexed()] {
        let bytes = bmp::encode(&image);
        for len in 0..bytes.len() {
            assert!(bmp::decode(&bytes[..len]).is_err(), "{} bytes of {}", len, bytes.len());
        }
    }
}

fn provinces(csv: &str) -> Provinces {
    let mut report = Report::default();
    let p = data::provinces::parse_definitions(&Source::from_text("map/definition.csv", csv.to_string()), &mut report);
    assert!(report.issues.is_empty(), "{:?}", report.issues);
    p
}

const A: [u8; 3] = [10, 0, 0];
const B: [u8; 3] = [20, 0, 0];
const C: [u8; 3] = [30, 0, 0];
const X: [u8; 3] = [99, 99, 99];

/// ```text
/// A A B B
/// A X B C
/// A A C C
/// ```
fn sample_map() -> ProvinceMap {
    let p = provinces(
        "0;0;0;0;land;false;unknown;0\n\
         1;10;0;0;land;false;plains;1\n\
         2;20;0;0;land;false;plains;1\n\
         3;30;0;0;sea;true;ocean;0\n",
    );
    let pixels = rgb(4, 3, vec![A, A, B, B, A, X, B, C, A, A, C, C]);
    ProvinceMap::build(&pixels, &p)
}

#[test]
fn every_pixel_gets_its_province() {
    let m = sample_map();
    assert_eq!((m.width(), m.height()), (4, 3));
    assert_eq!(m.province_at(0, 0), Some(ProvinceId(1)));
    assert_eq!(m.province_at(3, 1), Some(ProvinceId(3)));
    assert_eq!(m.province_at(1, 1), None, "unknown colour");
    assert_eq!(m.province_at(4, 0), None, "outside");
    assert_eq!(m.missing, vec![ProvinceId(0)]);
    assert_eq!(m.unknown_colors.len(), 1);
    assert_eq!((m.unknown_colors[0].color, m.unknown_colors[0].pixels, m.unknown_colors[0].first), (X, 1, (1, 1)));
    let a = m.extents[&ProvinceId(1)];
    assert_eq!(a.pixels, 5);
    assert_eq!(a.bounds, PixelBox { min_x: 0, min_y: 0, max_x: 1, max_y: 2 });
    let c = m.extents[&ProvinceId(3)];
    assert_eq!((c.pixels, c.bounds), (3, PixelBox { min_x: 2, min_y: 1, max_x: 3, max_y: 2 }));
}

#[test]
fn borders_count_pixel_edges() {
    let m = sample_map();
    let border = |a, b, contacts| Border { a: ProvinceId(a), b: ProvinceId(b), contacts };
    // 1-2: (1,0)|(2,0). 1-3: (1,2)|(2,2). 2-3: (3,0) over (3,1), (2,1) over (2,2), (2,1)|(3,1).
    // The unknown pixel at (1,1) borders nothing.
    assert_eq!(m.borders(), vec![border(1, 2, 1), border(1, 3, 1), border(2, 3, 3)]);
    // Right column B C C against left column A A A.
    assert_eq!(m.seam_borders(), vec![border(1, 2, 1), border(1, 3, 2)]);
}
