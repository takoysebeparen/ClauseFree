//! Political colouring on a synthetic map, and the whole real map when `HOI4_DIR` is set.

use std::path::Path;

use data::Color;
use data::provinces::{ProvinceId, ProvinceKind};
use data::states::StateId;
use data::{Database, LoadOptions, Tag};
use map::{ProvinceMap, Raster};
use render::colors::{hsv_to_rgb, to_rgb};
use render::{BorderKind, PoliticalLayout, PoliticalStyle, ProvinceClass, downscale, write_png};

#[test]
fn hsv_conversion_follows_the_standard_model() {
    assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), [255, 0, 0]);
    assert_eq!(hsv_to_rgb(1.0 / 3.0, 1.0, 1.0), [0, 255, 0]);
    assert_eq!(hsv_to_rgb(2.0 / 3.0, 1.0, 1.0), [0, 0, 255]);
    assert_eq!(hsv_to_rgb(1.0, 1.0, 1.0), [255, 0, 0], "hue 1 wraps to 0");
    assert_eq!(hsv_to_rgb(0.5, 0.0, 0.5), [128, 128, 128], "no saturation is grey");
    assert_eq!(hsv_to_rgb(-1.0, 2.0, f64::NAN), [0, 0, 0], "clamped, NaN is 0");
    // GER in colors.txt is hsv { 0.1 0.15 0.4 }: a dark olive grey.
    let c = |s: &str| common::Fixed::parse(s).expect("number");
    assert_eq!(to_rgb(Color::Hsv([c("0.1"), c("0.15"), c("0.4")])), [102, 96, 87]);
    assert_eq!(to_rgb(Color::Rgb([1, 2, 3])), [1, 2, 3]);
}

#[test]
fn border_kinds() {
    let tag = |t: &str| Tag::parse(t).expect("tag");
    let land = |s: u32, o: &str| ProvinceClass::Land { state: Some(StateId(s)), owner: Some(tag(o)) };
    let sea = ProvinceClass::Water { lake: false };
    let lake = ProvinceClass::Water { lake: true };
    assert_eq!(PoliticalLayout::border(sea, lake), None);
    assert_eq!(PoliticalLayout::border(sea, land(1, "AAA")), Some(BorderKind::Country));
    assert_eq!(PoliticalLayout::border(land(1, "AAA"), land(2, "BBB")), Some(BorderKind::Country));
    assert_eq!(PoliticalLayout::border(land(1, "AAA"), land(2, "AAA")), Some(BorderKind::State));
    assert_eq!(PoliticalLayout::border(land(1, "AAA"), land(1, "AAA")), Some(BorderKind::Province));
    let unowned = ProvinceClass::Land { state: None, owner: None };
    assert_eq!(PoliticalLayout::border(unowned, land(1, "AAA")), Some(BorderKind::Country));
    assert!(BorderKind::Country < BorderKind::State && BorderKind::State < BorderKind::Province);
}

/// The map wraps east-west, so a border between the last column and the first is drawn on the last column.
#[test]
fn borders_cross_the_east_west_seam() {
    let mut report = data::report::Report::default();
    let csv = "0;0;0;0;land;false;unknown;0\n1;10;0;0;land;false;plains;1\n2;20;0;0;sea;true;ocean;0\n";
    let provinces = data::provinces::parse_definitions(
        &data::source::Source::from_text("map/definition.csv", csv.to_string()),
        &mut report,
    );
    let (land, sea) = ([10, 0, 0], [20, 0, 0]);
    // land sea sea | (wraps to) land
    let pixels = Raster::from_vec(3, 1, vec![land, sea, sea]).expect("size");
    let map = ProvinceMap::build(&pixels, &provinces);
    let mut layout = PoliticalLayout::default();
    layout.classes.insert(ProvinceId(1), ProvinceClass::Land { state: None, owner: None });
    layout.classes.insert(ProvinceId(2), ProvinceClass::Water { lake: false });
    let style = PoliticalStyle::default();
    let image = render::paint(&map, &layout, &Database::default(), &style);
    let rgb = |x: u32| image.get(x, 0).map(|p| [p[0], p[1], p[2]]);
    assert_eq!(rgb(0), Some(style.country_border), "land next to sea on its right");
    assert_eq!(rgb(1), Some(style.sea), "sea next to sea");
    assert_eq!(rgb(2), Some(style.country_border), "sea next to the land of column 0 across the seam");
}

#[test]
fn downscale_averages_blocks() {
    let image = Raster::from_vec(3, 1, vec![[0, 0, 0, 255], [100, 100, 100, 255], [7, 7, 7, 255]]).expect("size");
    let small = downscale(&image, 2);
    assert_eq!((small.width(), small.height()), (2, 1));
    assert_eq!(small.as_slice(), &[[50, 50, 50, 255], [7, 7, 7, 255]]);
    assert_eq!(downscale(&image, 1), image);
}

#[test]
fn png_has_the_right_header() {
    let image = Raster::from_vec(2, 1, vec![[1, 2, 3, 255], [4, 5, 6, 255]]).expect("size");
    let mut bytes = Vec::new();
    write_png(&image, &mut bytes).expect("encodes");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&bytes[16..24], &[0, 0, 0, 2, 0, 0, 0, 1], "width 2, height 1");
}

fn game() -> Option<(Database, sim::World, ProvinceMap)> {
    let dir = std::env::var("HOI4_DIR").ok()?;
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = Database::load(&vfs, &LoadOptions::default());
    let world = sim::World::from_database(&db, &sim::Setup::default()).expect("start world");
    let map = map::load_province_map(&vfs, &db.provinces).expect("provinces.bmp");
    Some((db, world, map))
}

/// Paints the real start-date map and writes it (full size and 1/4) to `target/m6/` for a look by eye.
#[test]
fn real_political_map() {
    let Some((db, world, map)) = game() else { return };
    let layout = PoliticalLayout::build(&db, &world);
    let owned = layout.classes.values().filter(|c| matches!(c, ProvinceClass::Land { owner: Some(_), .. })).count();
    let land = db.provinces.by_id.values().filter(|p| p.kind == ProvinceKind::Land).count();
    let uncoloured: Vec<Tag> = world
        .states
        .values()
        .filter_map(|c| c.owner)
        .filter(|t| db.countries.get(*t).and_then(render::colors::political_color).is_none())
        .collect();
    println!(
        "{land} land provinces, {owned} owned, {} stateless {:?}, {} in several states {:?}, owners without colour {:?}",
        layout.stateless_land.len(),
        &layout.stateless_land[..layout.stateless_land.len().min(10)],
        layout.in_several_states.len(),
        &layout.in_several_states[..layout.in_several_states.len().min(5)],
        uncoloured
    );
    assert!(uncoloured.is_empty(), "every owner at the start has a colour");
    assert!(layout.in_several_states.is_empty());

    let style = PoliticalStyle::default();
    let image = render::paint(&map, &layout, &db, &style);
    assert_eq!((image.width(), image.height()), (map.width(), map.height()));
    // Interior pixels of an owned province carry its owner's colour.
    let (id, extent) = map
        .extents
        .iter()
        .find(|(id, e)| {
            e.pixels > 400 && matches!(layout.classes.get(id), Some(ProvinceClass::Land { owner: Some(_), .. }))
        })
        .expect("a large owned province");
    let Some(ProvinceClass::Land { owner: Some(tag), .. }) = layout.classes.get(id) else { unreachable!() };
    let expected = render::colors::political_color(db.countries.get(*tag).expect("owner")).expect("colour");
    let b = extent.bounds;
    let interior = (b.min_y..=b.max_y)
        .flat_map(|y| (b.min_x..=b.max_x).map(move |x| (x, y)))
        .find(|&(x, y)| {
            [(0, 0), (1, 0), (0, 1)].iter().all(|(dx, dy)| map.province_at(x + dx, y + dy) == Some(ProvinceId(id.0)))
        })
        .expect("an interior pixel");
    let p = image.get(interior.0, interior.1).expect("inside");
    assert_eq!([p[0], p[1], p[2]], expected, "province {id:?} of {tag:?} at {interior:?}");

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m6");
    std::fs::create_dir_all(&dir).expect("target/m6");
    for (name, img) in [("political_full.png", image.clone()), ("political_quarter.png", downscale(&image, 4))] {
        let file = std::fs::File::create(dir.join(name)).expect("create png");
        write_png(&img, std::io::BufWriter::new(file)).expect("write png");
    }
}

/// Oracle O9: an occupied province takes its controller's colour (Albania's 3448 held by Italy), the owner's
/// state around it keeps the owner's, and the border between them is a country border.
#[test]
fn an_occupied_province_takes_its_controllers_colour() {
    let Some((db, mut world, _map)) = game() else { return };
    let (alb, ita) = (Tag::parse("ALB").expect("ALB"), Tag::parse("ITA").expect("ITA"));
    let (taken, kept) = (data::provinces::ProvinceId(3448), data::provinces::ProvinceId(9914));
    world.province_control.insert(taken, ita);
    let layout = PoliticalLayout::build(&db, &world);
    let class = |p| layout.classes.get(&p).copied().expect("land");
    assert!(matches!(class(taken), ProvinceClass::Land { owner: Some(t), .. } if t == ita));
    assert!(matches!(class(kept), ProvinceClass::Land { owner: Some(t), .. } if t == alb));
    assert_eq!(PoliticalLayout::border(class(taken), class(kept)), Some(render::BorderKind::Country));
}
