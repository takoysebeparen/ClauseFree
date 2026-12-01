//! The real installation (skipped without `HOI4_DIR`).

use std::path::Path;

use data::provinces::ProvinceKind;
use data::report::Report;
use map::{MapLayer, load_indexed_layer, load_province_map, load_rgb_layer};

fn game_vfs() -> Option<vfs::Vfs> {
    let dir = std::env::var("HOI4_DIR").ok()?;
    Some(vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir))))
}

#[test]
fn every_layer_decodes_and_full_size_layers_agree() {
    let Some(vfs) = game_vfs() else { return };
    let provinces = load_rgb_layer(&vfs, MapLayer::Provinces).expect("provinces.bmp");
    let (w, h) = (provinces.width(), provinces.height());
    for layer in [MapLayer::Heightmap, MapLayer::Terrain, MapLayer::Rivers, MapLayer::Cities] {
        let l = load_indexed_layer(&vfs, layer).unwrap_or_else(|e| panic!("{layer:?}: {e}"));
        assert_eq!((l.indices.width(), l.indices.height()), (w, h), "{layer:?} has the size of provinces.bmp");
    }
    let trees = load_indexed_layer(&vfs, MapLayer::Trees).expect("trees.bmp");
    let normals = load_rgb_layer(&vfs, MapLayer::Normals).expect("world_normal.bmp");
    println!(
        "provinces {w} x {h}; trees {} x {}; normals {} x {}",
        trees.indices.width(),
        trees.indices.height(),
        normals.width(),
        normals.height()
    );
}

/// The heightmap's palette is a grey ramp with index = grey level, so the index can be used as the height.
#[test]
fn heightmap_palette_is_the_identity_grey_ramp() {
    let Some(vfs) = game_vfs() else { return };
    let height = load_indexed_layer(&vfs, MapLayer::Heightmap).expect("heightmap.bmp");
    assert_eq!(height.palette.len(), 256);
    for (i, c) in height.palette.iter().enumerate() {
        assert_eq!(*c, [i as u8; 3], "palette entry {i}");
    }
}

#[test]
fn provinces_bitmap_matches_definitions() {
    let Some(vfs) = game_vfs() else { return };
    let mut report = Report::default();
    let provinces = data::provinces::load(&vfs, &mut report);
    let map = load_province_map(&vfs, &provinces).expect("provinces.bmp");

    let unknown_pixels: u64 = map.unknown_colors.iter().map(|u| u.pixels).sum();
    let borders = map.borders();
    let seam = map.seam_borders();
    println!(
        "{} provinces defined, {} on the map, {} missing {:?}; {} unknown colours ({} px) {:?}; {} borders, {} across the seam",
        provinces.len(),
        map.extents.len(),
        map.missing.len(),
        &map.missing[..map.missing.len().min(10)],
        map.unknown_colors.len(),
        unknown_pixels,
        &map.unknown_colors[..map.unknown_colors.len().min(5)],
        borders.len(),
        seam.len()
    );
    let contacts: u64 = borders.iter().map(|b| u64::from(b.contacts)).sum();
    println!("{contacts} pixel edges on borders; first {:?}", &borders[..borders.len().min(3)]);

    // Every pixel is accounted for.
    let on_map: u64 = map.extents.values().map(|e| e.pixels).sum();
    assert_eq!(on_map + unknown_pixels, u64::from(map.width()) * u64::from(map.height()));
    // Every land province is drawn. Province 0 (black, terrain "unknown") is a placeholder that is not on the map
    // in 1.20 and is not counted.
    let missing_land: Vec<_> = map
        .missing
        .iter()
        .filter(|id| id.0 != 0 && provinces.get(**id).is_some_and(|p| p.kind == ProvinceKind::Land))
        .collect();
    assert!(missing_land.is_empty(), "land provinces without pixels: {missing_land:?}");
    // Borders are sorted, unique and between different provinces.
    assert!(borders.windows(2).all(|w| (w[0].a, w[0].b) < (w[1].a, w[1].b)));
    assert!(borders.iter().all(|b| b.a < b.b && b.contacts > 0));
}
