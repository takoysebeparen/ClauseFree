//! Country colours over the terrain on a synthetic map, and on the real map when `HOI4_DIR` is set.

use std::collections::BTreeMap;
use std::path::Path;

use data::provinces::{ProvinceId, ProvinceKind};
use data::{Database, LoadOptions, Tag};
use map::{ProvinceMap, Raster};
use render::overlay::{self, OverlayStyle};
use render::{PoliticalLayout, ProvinceClass, downscale, write_png};

fn tag(t: &str) -> Tag {
    Tag::parse(t).expect("tag")
}

/// ```text
/// S A A A A A A A A B B B S    (one row; S = sea, A and B = two countries)
/// ```
fn sample() -> (ProvinceMap, PoliticalLayout) {
    let mut report = data::report::Report::default();
    let csv = "0;0;0;0;land;false;unknown;0\n\
               1;10;0;0;land;false;plains;1\n\
               2;20;0;0;land;false;plains;1\n\
               3;30;0;0;sea;true;ocean;0\n";
    let provinces = data::provinces::parse_definitions(
        &data::source::Source::from_text("map/definition.csv", csv.to_string()),
        &mut report,
    );
    let (a, b, s) = ([10, 0, 0], [20, 0, 0], [30, 0, 0]);
    let row = vec![s, a, a, a, a, a, a, a, a, b, b, b, s];
    let map = ProvinceMap::build(&Raster::from_vec(13, 1, row).expect("size"), &provinces);
    let mut layout = PoliticalLayout::default();
    layout.classes.insert(ProvinceId(1), ProvinceClass::Land { state: None, owner: Some(tag("AAA")) });
    layout.classes.insert(ProvinceId(2), ProvinceClass::Land { state: None, owner: Some(tag("BBB")) });
    layout.classes.insert(ProvinceId(3), ProvinceClass::Water { lake: false });
    (map, layout)
}

#[test]
fn colour_is_full_on_the_edge_and_fades_inside() {
    let (map, layout) = sample();
    let terrain = Raster::from_fn(13, 1, |_, _| [100, 100, 100, 255]);
    let colours = BTreeMap::from([(tag("AAA"), [200, 0, 0]), (tag("BBB"), [0, 0, 200])]);
    // Band of 2 pixels for every country; interior keeps 40 % of the colour.
    let style = OverlayStyle { thickness: (2.0, 2.0), size: (0.0, 1.0), fade: 0.6 };
    let image = overlay::paint_with_colours(&map, &layout, &colours, &terrain, &style).expect("same size");
    let px = |x: u32| image.get(x, 0).copied().expect("inside");
    assert_eq!(px(0), [100, 100, 100, 255], "sea stays terrain");
    assert_eq!(px(12), [100, 100, 100, 255], "sea stays terrain");
    assert_eq!(px(1), [200, 0, 0, 255], "coast: full colour");
    assert_eq!(px(8), [200, 0, 0, 255], "border with B: full colour");
    // One pixel in: opacity 0.7, 100 + (200 − 100) × 0.7 = 170, 100 × 0.3 = 30.
    assert_eq!(px(2), [170, 30, 30, 255]);
    // Deep inside: opacity 0.4.
    assert_eq!(px(4), [140, 60, 60, 255]);
    assert_eq!(px(10), [30, 30, 170, 255], "B is 3 pixels wide: its middle is 1 pixel from both edges");

    // An owner without a colour is left as terrain.
    let only_a = BTreeMap::from([(tag("AAA"), [200, 0, 0])]);
    let image = overlay::paint_with_colours(&map, &layout, &only_a, &terrain, &style).expect("same size");
    assert_eq!(image.get(10, 0).copied(), Some([100, 100, 100, 255]));
    // A's edge next to B is still an edge.
    assert_eq!(image.get(8, 0).copied(), Some([200, 0, 0, 255]));

    // The GPU layers: colour with alpha, relative depth × 255.
    let layers = overlay::layers(&map, &layout, &colours, &style);
    assert_eq!(layers.colour.get(0, 0).copied(), Some([0, 0, 0, 0]), "sea: nothing drawn");
    assert_eq!(layers.colour.get(2, 0).copied(), Some([200, 0, 0, 255]));
    assert_eq!(layers.depth.get(1, 0).copied(), Some(0), "edge");
    assert_eq!(layers.depth.get(2, 0).copied(), Some(128), "half the 2-pixel band");
    assert_eq!(layers.depth.get(4, 0).copied(), Some(255), "deeper than the band");
    assert_eq!(layers.depth.get(0, 0).copied(), Some(255), "sea");

    let wrong = Raster::from_fn(2, 2, |_, _| [0; 4]);
    assert!(overlay::paint_with_colours(&map, &layout, &colours, &wrong, &style).is_err());
}

fn game() -> Option<(vfs::Vfs, Database, sim::World, ProvinceMap)> {
    let dir = std::env::var("HOI4_DIR").ok()?;
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = Database::load(&vfs, &LoadOptions::default());
    let world = sim::World::from_database(&db, &sim::Setup::default()).expect("start world");
    let map = map::load_province_map(&vfs, &db.provinces).expect("provinces.bmp");
    Some((vfs, db, world, map))
}

/// Paints the real start-date overlay and writes it (full size and 1/4) to `target/m6/` for a look by eye.
#[test]
fn real_overlay() {
    let Some((vfs, db, world, map)) = game() else { return };
    let style = OverlayStyle::from_defines(&db.defines).expect("gradient border defines");
    println!("{style:?}");
    assert_eq!((style.thickness, style.size), ((5.0, 25.0), (300.0, 9000.0)), "values in 00_graphics.lua 1.20");

    let inputs = render::terrain::TerrainInputs::load(&vfs, &db, (map.width(), map.height())).expect("terrain");
    let (terrain, _) = render::terrain::paint(&inputs, &render::terrain::TerrainStyle::default());
    let layout = PoliticalLayout::build(&db, &world);
    let image = overlay::paint(&map, &layout, &db, &terrain, &style).expect("overlay");

    // A sea pixel keeps the terrain; land pixels of owned provinces change.
    let sea = map
        .extents
        .iter()
        .find(|(id, e)| e.pixels > 1000 && db.provinces.get(**id).is_some_and(|p| p.kind == ProvinceKind::Sea))
        .map(|(_, e)| e.bounds)
        .expect("a sea province");
    let (sx, sy) = ((sea.min_x + sea.max_x) / 2, (sea.min_y + sea.max_y) / 2);
    if map.province_at(sx, sy).and_then(|id| db.provinces.get(id)).is_some_and(|p| p.kind == ProvinceKind::Sea) {
        assert_eq!(image.get(sx, sy), terrain.get(sx, sy));
    }
    let changed = image.as_slice().iter().zip(terrain.as_slice()).filter(|(a, b)| a != b).count();
    println!("{changed} pixels coloured");
    assert!(changed > 1_000_000, "most land is owned at the start");

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m6");
    std::fs::create_dir_all(&dir).expect("target/m6");
    for (name, img) in [("overlay_full.png", image.clone()), ("overlay_quarter.png", downscale(&image, 4))] {
        let file = std::fs::File::create(dir.join(name)).expect("create png");
        write_png(&img, std::io::BufWriter::new(file)).expect("write png");
    }
}
