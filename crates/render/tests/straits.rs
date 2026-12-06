//! Sea crossings on a synthetic map, and on the real map when `HOI4_DIR` is set.

use std::path::Path;

use data::provinces::ProvinceId;
use data::{Database, LoadOptions};
use map::{ProvinceMap, Raster};
use render::straits::{self, StraitStyle};
use render::{PoliticalLayout, ProvinceClass};

/// ```text
///   x: 0 1 2 3 4 5 6 7 8 9
/// y 0: A A A S S S S B B B
///   1: A A A A S S S B B B
///   2: A A A S S S S S B B
/// ```
/// A and B are land, S is sea. The closest coast pixels: (3, 1) of A and (7, 1) of B, 4 apart. Across the seam,
/// column 9 (B) touches column 0 (A), but neither touches water there.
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
    let pixels = vec![
        a, a, a, s, s, s, s, b, b, b, //
        a, a, a, a, s, s, s, b, b, b, //
        a, a, a, s, s, s, s, s, b, b, //
    ];
    let map = ProvinceMap::build(&Raster::from_vec(10, 3, pixels).expect("size"), &provinces);
    let mut layout = PoliticalLayout::default();
    let land = ProvinceClass::Land { state: None, owner: None };
    layout.classes.insert(ProvinceId(1), land);
    layout.classes.insert(ProvinceId(2), land);
    layout.classes.insert(ProvinceId(3), ProvinceClass::Water { lake: false });
    (map, layout)
}

#[test]
fn crossings_between_the_closest_coasts_or_given_points() {
    let (map, layout) = sample();
    let style = StraitStyle { width: 9.0, period: 3.0, ..StraitStyle::default() };
    let pairs = [
        (ProvinceId(1), ProvinceId(2), None, None),
        // Rows counted from the bottom: y = 2 is the top row here.
        (ProvinceId(1), ProvinceId(2), Some([2, 2]), Some([6, 0])),
        // Across the east-west seam: 8 apart inside the map, 2 across the seam.
        (ProvinceId(1), ProvinceId(2), Some([1, 2]), Some([9, 2])),
        (ProvinceId(1), ProvinceId(2), Some([2, 2]), Some([80, 0])),
        (ProvinceId(1), ProvinceId(9), None, None),
    ];
    let (placed, unplaced) = straits::place(&map, &layout, &pairs, &style);
    assert_eq!(placed.len(), 3);
    assert_eq!((placed[0].a, placed[0].b), ([3.5, 1.5], [7.5, 1.5]));
    assert_eq!(placed[0].repeats, 1, "4 / 3 rounds to 1");
    assert_eq!((placed[1].a, placed[1].b), ([2.5, 0.5], [6.5, 2.5]));
    assert_eq!(placed[1].repeats, 1, "√20 / 3 ≈ 1.49 rounds to 1");
    assert_eq!((placed[2].a, placed[2].b), ([1.5, 0.5], [-0.5, 0.5]), "b moved a map width west");
    assert_eq!(placed[2].length(), 2.0);
    assert_eq!(unplaced.len(), 2);
    assert_eq!(unplaced[0].reason, "coordinates outside the map");
    assert_eq!(unplaced[1].reason, "a province has no coast pixel");
}

#[test]
fn real_crossings() {
    let Some(dir) = std::env::var("HOI4_DIR").ok() else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = Database::load(&vfs, &LoadOptions::default());
    let world = sim::World::from_database(&db, &sim::Setup::default()).expect("start world");
    let map = map::load_province_map(&vfs, &db.provinces).expect("provinces.bmp");
    let layout = PoliticalLayout::build(&db, &world);
    let started = std::time::Instant::now();
    let (placed, unplaced) = straits::straits(&map, &layout, &db, &StraitStyle::default());
    println!("{} crossings placed, {} not, in {:?}", placed.len(), unplaced.len(), started.elapsed());
    for u in &unplaced {
        println!("unplaced {:?}", u);
    }
    let mut lengths: Vec<f32> = placed.iter().map(|s| s.length()).collect();
    lengths.sort_by(f32::total_cmp);
    println!(
        "length min {:.1} median {:.1} max {:.1}",
        lengths[0],
        lengths[lengths.len() / 2],
        lengths[lengths.len() - 1]
    );
    // Fyn (3325) and Jylland (3277): the Little Belt, a few pixels wide.
    let belt =
        placed.iter().find(|s| (s.from, s.to) == (ProvinceId(3277), ProvinceId(3325))).expect("Fyn-Jylland crossing");
    println!("Fyn-Jylland {belt:?}");
    assert!(belt.length() < 15.0);
    assert!(placed.len() + unplaced.len() == 148, "151 sea adjacencies on 1.20, 3 of them canals with a rule");
    assert!(unplaced.is_empty());
    // A crossing spans water: no longer than a sea crossing can be (the longest on 1.20 is far below the map).
    assert!(lengths[lengths.len() - 1] < 200.0);
}
