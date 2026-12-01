//! The terrain view on the real map (skipped without `HOI4_DIR`). Writes PNGs to `target/m6/` for a look by eye.

use std::path::Path;

use data::{Database, LoadOptions};
use map::Raster;
use render::terrain::{ATLAS_PATH, TerrainInputs, TerrainStyle, paint};
use render::{downscale, write_png};

fn save(name: &str, image: &Raster<[u8; 4]>) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m6");
    std::fs::create_dir_all(&dir).expect("target/m6");
    let file = std::fs::File::create(dir.join(name)).expect("create png");
    write_png(image, std::io::BufWriter::new(file)).expect("write png");
}

#[test]
fn real_terrain_view() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _) = Database::load(&vfs, &LoadOptions::default());
    let size = {
        let p = map::load_rgb_layer(&vfs, map::MapLayer::Provinces).expect("provinces.bmp");
        (p.width(), p.height())
    };
    let inputs = TerrainInputs::load(&vfs, &db, size).unwrap_or_else(|e| panic!("{e}"));
    // One atlas texel per map pixel: 2048 / 128 = 16 texels per tile, 4 tiles across.
    assert_eq!((inputs.atlas.width, inputs.atlas.height), (64, 64));
    assert_eq!((inputs.underwater.width, inputs.underwater.height), (32, 32));

    let started = std::time::Instant::now();
    let (image, report) = paint(&inputs, &TerrainStyle::default());
    println!("painted in {:?}", started.elapsed());
    assert_eq!((image.width(), image.height()), size);
    let total = u64::from(size.0) * u64::from(size.1);
    let untextured: u64 = report.untextured.values().sum();
    println!(
        "water {} of {total} pixels; land without atlas tile {untextured} {:?}",
        report.water_pixels, report.untextured
    );
    assert!(untextured * 100_000 < total, "almost every land pixel has a tile");
    // Water covers most of the map (sea is about 62% of the pixels).
    assert!(report.water_pixels * 2 > total);

    save("terrain_quarter.png", &downscale(&image, 4));
    save("terrain_full.png", &image);

    // The full-size atlas, to check the texture decoder by eye.
    let bytes = vfs.read(ATLAS_PATH).expect("atlas");
    let atlas = dds::Dds::parse(&bytes).and_then(|d| d.decode(0)).expect("atlas level 0");
    let raster = Raster::from_vec(atlas.width, atlas.height, atlas.pixels).expect("size");
    save("atlas_quarter.png", &downscale(&raster, 4));
}
