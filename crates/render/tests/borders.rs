//! Border lines on a synthetic map, and on the real map when `HOI4_DIR` is set.

use std::collections::BTreeMap;
use std::path::Path;

use data::provinces::ProvinceId;
use data::states::StateId;
use data::strategic_regions::RegionId;
use data::{Database, LoadOptions, Tag};
use map::{ProvinceMap, Raster};
use render::borders::{self, BorderRules, BorderStyle, Line, LineKind, SegmentGrid};
use render::{PoliticalLayout, ProvinceClass};

fn tag(t: &str) -> Tag {
    Tag::parse(t).expect("tag")
}

/// ```text
///   x: 0 1 2 3 4 5
/// y 0: D A B B S S      D, A: owner XXX, state 1     S: sea, region 1
///   1: A A B B S T      B:    owner XXX, state 2     T: sea, region 2
///   2: C C B B S T      C:    owner YYY, state 3
///   3: C C C C S T
/// ```
/// The map wraps: column 5 touches column 0 (sea against land: a coast, no line).
fn sample() -> (ProvinceMap, PoliticalLayout, BorderRules) {
    let mut report = data::report::Report::default();
    let csv = "0;0;0;0;land;false;unknown;0\n\
               1;10;0;0;land;false;plains;1\n\
               2;20;0;0;land;false;plains;1\n\
               3;30;0;0;land;false;plains;1\n\
               4;40;0;0;land;false;plains;1\n\
               5;50;0;0;sea;true;ocean;0\n\
               6;60;0;0;sea;true;ocean;0\n";
    let provinces = data::provinces::parse_definitions(
        &data::source::Source::from_text("map/definition.csv", csv.to_string()),
        &mut report,
    );
    let (a, b, c, d, s, t) = ([10, 0, 0], [20, 0, 0], [30, 0, 0], [40, 0, 0], [50, 0, 0], [60, 0, 0]);
    let pixels = vec![
        d, a, b, b, s, s, //
        a, a, b, b, s, t, //
        c, c, b, b, s, t, //
        c, c, c, c, s, t, //
    ];
    let map = ProvinceMap::build(&Raster::from_vec(6, 4, pixels).expect("size"), &provinces);
    let land = |owner: &str, state: u32| ProvinceClass::Land { state: Some(StateId(state)), owner: Some(tag(owner)) };
    let mut layout = PoliticalLayout::default();
    layout.classes.insert(ProvinceId(1), land("XXX", 1));
    layout.classes.insert(ProvinceId(2), land("XXX", 2));
    layout.classes.insert(ProvinceId(3), land("YYY", 3));
    layout.classes.insert(ProvinceId(4), land("XXX", 1));
    layout.classes.insert(ProvinceId(5), ProvinceClass::Water { lake: false });
    layout.classes.insert(ProvinceId(6), ProvinceClass::Water { lake: false });
    let regions = BTreeMap::from([(ProvinceId(5), RegionId(1)), (ProvinceId(6), RegionId(2))]);
    (map, layout, BorderRules { regions, ..BorderRules::default() })
}

fn of_kind(lines: &[Line], kind: LineKind) -> Vec<&Line> {
    lines.iter().filter(|l| l.kind == kind).collect()
}

#[test]
fn kinds_between_classes() {
    let land = |o: &str, s: u32| ProvinceClass::Land { state: Some(StateId(s)), owner: Some(tag(o)) };
    let sea = ProvinceClass::Water { lake: false };
    let lake = ProvinceClass::Water { lake: true };
    let (r1, r2) = (Some(RegionId(1)), Some(RegionId(2)));
    assert_eq!(LineKind::between(land("AAA", 1), land("BBB", 2), None, None), Some(LineKind::Country));
    assert_eq!(LineKind::between(land("AAA", 1), land("AAA", 2), None, None), Some(LineKind::State));
    assert_eq!(LineKind::between(land("AAA", 1), land("AAA", 1), r1, r2), Some(LineKind::Province));
    let unowned = ProvinceClass::Land { state: None, owner: None };
    assert_eq!(LineKind::between(land("AAA", 1), unowned, None, None), Some(LineKind::Country));
    assert_eq!(LineKind::between(sea, sea, r1, r1), Some(LineKind::Sea));
    assert_eq!(LineKind::between(sea, sea, r1, r2), Some(LineKind::SeaRegion));
    assert_eq!(LineKind::between(sea, land("AAA", 1), r1, r1), None, "coast");
    assert_eq!(LineKind::between(lake, sea, r1, r1), None);
    assert_eq!(LineKind::between(lake, lake, r1, r1), None);
    assert_eq!(LineKind::ALL.map(LineKind::index), [0, 1, 2, 3, 4, 5, 6, 7]);
}

#[test]
fn lines_follow_pixel_edges_and_meet_at_junctions() {
    let (map, layout, rules) = sample();
    let lines = borders::lines(&map, &layout, &rules);
    for l in &lines {
        println!("{:?} closed={} {:?}", l.kind, l.closed, l.points);
    }
    assert!(lines.iter().all(|l| !l.closed));

    // D | A: from the top edge down and west to the corner where the sea-region line ends.
    let province = of_kind(&lines, LineKind::Province);
    assert_eq!(province.len(), 1);
    assert_eq!(province[0].points.first(), Some(&[1.0, 0.0]));
    assert_eq!(province[0].points.last(), Some(&[0.0, 1.0]));
    assert_eq!(province[0].points.len(), 4);

    // A | B: straight down x = 2 to the junction at (2, 2), where smoothing must not move it.
    let state = of_kind(&lines, LineKind::State);
    assert_eq!(state.len(), 1);
    assert!(state[0].points.iter().all(|p| p[0] == 2.0));
    assert_eq!((state[0].points.first(), state[0].points.last()), (Some(&[2.0, 0.0]), Some(&[2.0, 2.0])));

    // XXX against YYY: two chains from the junction (2, 2): west to (0, 2), and down and east along B / C to (4, 3)
    // (C against B is one pair, so the corner at (2, 3) does not cut it).
    let country = of_kind(&lines, LineKind::Country);
    assert_eq!(country.len(), 2);
    let ends: Vec<_> = country.iter().map(|l| (l.points[0], l.points[l.points.len() - 1])).collect();
    // A chain may be walked from either end (it starts at whichever end comes first, row by row).
    let has = |a: [f32; 2], b: [f32; 2]| ends.contains(&(a, b)) || ends.contains(&(b, a));
    assert!(has([2.0, 2.0], [0.0, 2.0]), "{ends:?}");
    assert!(has([2.0, 2.0], [4.0, 3.0]), "{ends:?}");

    // S | T: from the corner (0, 1) west across the seam (corner x = 0 is also x = 6; the line goes on at x < 0),
    // then down to the bottom edge, without a jump of a whole map width.
    let sea_region = of_kind(&lines, LineKind::SeaRegion);
    assert_eq!(sea_region.len(), 1);
    let p = &sea_region[0].points;
    assert_eq!(p.first(), Some(&[0.0, 1.0]));
    assert_eq!(p.last(), Some(&[-1.0, 4.0]));
    for pair in p.windows(2) {
        let step = ((pair[1][0] - pair[0][0]).powi(2) + (pair[1][1] - pair[0][1]).powi(2)).sqrt();
        assert!(step <= 1.0, "no jump between {pair:?}");
    }
    assert!(of_kind(&lines, LineKind::Sea).is_empty());
}

#[test]
fn impassable_and_demilitarized_borders() {
    let (map, layout, rules) = sample();
    let kinds = |rules: &BorderRules| -> Vec<LineKind> {
        let mut k: Vec<LineKind> = borders::lines(&map, &layout, rules).iter().map(|l| l.kind).collect();
        k.sort();
        k
    };
    // State 2 (B) demilitarised: its state border with A and its country border with C take the highlight; the
    // province line D | A and the sea-region line stay; B's coast stays bare.
    let dmz = BorderRules { demilitarized: [StateId(2)].into(), ..rules.clone() };
    assert_eq!(
        kinds(&dmz),
        vec![
            LineKind::Province,
            LineKind::Country,
            LineKind::SeaRegion,
            LineKind::DemilitarizedState,
            LineKind::DemilitarizedCountry,
        ]
    );
    // State 1 (D and A) impassable: its outline against B and C becomes impassable, D | A inside it stays a
    // province line; C | B is not on its outline.
    let impassable = BorderRules { impassable_states: [StateId(1)].into(), ..rules.clone() };
    assert_eq!(
        kinds(&impassable),
        vec![LineKind::Province, LineKind::Country, LineKind::Impassable, LineKind::Impassable, LineKind::SeaRegion]
    );
    // An impassable adjacency between D (4) and A (1) overrides their province line.
    let pair = BorderRules { impassable_pairs: [(ProvinceId(1), ProvinceId(4))].into(), ..rules };
    assert!(borders::lines(&map, &layout, &pair).iter().any(|l| l.kind == LineKind::Impassable));
    assert!(!borders::lines(&map, &layout, &pair).iter().any(|l| l.kind == LineKind::Province));
}

#[test]
fn loops_and_the_segment_grid() {
    // A 3 × 3 island of province 2 in province 1, both land of one state: one closed province loop.
    let mut report = data::report::Report::default();
    let csv = "0;0;0;0;land;false;unknown;0\n1;10;0;0;land;false;plains;1\n2;20;0;0;land;false;plains;1\n";
    let provinces = data::provinces::parse_definitions(
        &data::source::Source::from_text("map/definition.csv", csv.to_string()),
        &mut report,
    );
    let raster =
        Raster::from_fn(
            20,
            12,
            |x, y| if (8..11).contains(&x) && (4..7).contains(&y) { [20, 0, 0] } else { [10, 0, 0] },
        );
    let map = ProvinceMap::build(&raster, &provinces);
    let land = ProvinceClass::Land { state: Some(StateId(1)), owner: Some(tag("XXX")) };
    let mut layout = PoliticalLayout::default();
    layout.classes.insert(ProvinceId(1), land);
    layout.classes.insert(ProvinceId(2), land);
    let lines = borders::lines(&map, &layout, &BorderRules::default());
    assert_eq!(lines.len(), 1);
    let island = &lines[0];
    assert!(island.closed);
    assert_eq!(island.kind, LineKind::Province);
    assert_eq!(island.points.len(), 12, "one point per pixel edge");
    // Smoothing rounds the corners but the loop stays around the island's centre (9.5, 5.5).
    let n = island.points.len() as f32;
    let centre = island.points.iter().fold([0.0, 0.0], |s, p| [s[0] + p[0] / n, s[1] + p[1] / n]);
    assert!((centre[0] - 9.5).abs() < 1e-5 && (centre[1] - 5.5).abs() < 1e-5, "{centre:?}");
    assert_eq!(island.segments().count(), 12, "a loop's closing segment counts");

    let grid = SegmentGrid::build(&lines, (20, 12));
    assert_eq!((grid.cell, grid.columns, grid.rows), (8, 3, 2));
    assert_eq!(grid.offsets.len(), 7);
    assert_eq!(grid.segments.len(), 12);
    // Every segment is listed in the cell of its midpoint, with its kind.
    for (i, s) in grid.segments.iter().enumerate() {
        let (mx, my) = ((s[0] + s[2]) / 2.0, (s[1] + s[3]) / 2.0);
        let cell = (my as u32 / 8) * grid.columns + mx as u32 / 8;
        let range = grid.offsets[cell as usize] as usize..grid.offsets[cell as usize + 1] as usize;
        assert!(grid.entries[range].contains(&(i as u32 * 8 + LineKind::Province.index())), "segment {i}");
    }
}

#[test]
fn real_border_lines() {
    let Some(dir) = std::env::var("HOI4_DIR").ok() else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = Database::load(&vfs, &LoadOptions::default());
    let world = sim::World::from_database(&db, &sim::Setup::default()).expect("start world");
    let map = map::load_province_map(&vfs, &db.provinces).expect("provinces.bmp");
    let layout = PoliticalLayout::build(&db, &world);

    let style = BorderStyle::from_defines(&db.defines).expect("border defines");
    assert_eq!(style.width, 1.5, "BORDER_WIDTH in 00_graphics.lua 1.20");
    assert_eq!((style.province_fade, style.state_fade), ((200.0, 300.0), (400.0, 500.0)));
    assert_eq!(style.demilitarized, [1.0, 0.06, 0.0, 0.9], "BORDER_COLOR_DEMILITARIZED_* in 1.20");

    let profiles = borders::load_profiles(&vfs, &style).expect("border textures");
    for (kind, p) in LineKind::ALL.iter().zip(&profiles) {
        let total = p.cumulative()[borders::PROFILE_SAMPLES];
        println!(
            "{kind:?}: mean alpha {:.3}, peak {:.3}",
            total[3],
            p.samples.iter().map(|s| s[3]).fold(0.0, f32::max)
        );
        assert!(total[3] > 0.05 && total[3] < 1.0);
    }
    // The pulse steps of the two highlighted kinds; their middle step is the mean drawn without the pulse, and the
    // line is more opaque at the pulse's top than at its bottom.
    let pulse = borders::load_pulse_profiles(&vfs, &style).expect("border textures");
    let highlighted: Vec<_> = LineKind::ALL.iter().zip(&profiles).filter(|(k, _)| k.demilitarized()).collect();
    assert_eq!(pulse.len(), highlighted.len() * borders::PULSE_STEPS);
    for (i, (kind, mean)) in highlighted.iter().enumerate() {
        let steps = &pulse[i * borders::PULSE_STEPS..(i + 1) * borders::PULSE_STEPS];
        assert_eq!(&steps[borders::PULSE_STEPS / 2], *mean, "{kind:?}");
        let alpha = |p: &borders::BorderProfile| p.cumulative()[borders::PROFILE_SAMPLES][3];
        let (bottom, top) = (alpha(&steps[0]), alpha(&steps[borders::PULSE_STEPS - 1]));
        println!("{kind:?}: mean alpha {bottom:.3} at the pulse's bottom, {top:.3} at its top");
        assert!(top > bottom, "{kind:?}");
    }

    let rules = BorderRules::from_database(&db);
    println!(
        "demilitarised states {:?}, {} impassable states, {} impassable pairs",
        rules.demilitarized,
        rules.impassable_states.len(),
        rules.impassable_pairs.len()
    );
    // Rhineland (42), Moselland (51), Danzig (85), Baden (978) in their plain history; Bursa's is inside an `if`.
    for id in [42, 51, 85, 978] {
        assert!(rules.demilitarized.contains(&StateId(id)), "state {id}");
    }
    let started = std::time::Instant::now();
    let lines = borders::lines(&map, &layout, &rules);
    let grid = SegmentGrid::build(&lines, (map.width(), map.height()));
    println!(
        "{} lines, {} segments, {} grid entries in {:?}",
        lines.len(),
        grid.segments.len(),
        grid.entries.len(),
        started.elapsed()
    );
    let mut per_kind = BTreeMap::new();
    for l in &lines {
        *per_kind.entry(l.kind).or_insert(0usize) += 1;
    }
    println!("{per_kind:?}");
    for kind in LineKind::ALL {
        assert!(per_kind.get(&kind).copied().unwrap_or(0) > 10, "{kind:?} lines exist");
    }
    let w = map.width() as f32;
    for l in &lines {
        assert!(l.points.len() >= 2);
        for p in &l.points {
            assert!(p[0].is_finite() && p[1].is_finite() && p[0] > -w && p[0] < 2.0 * w);
            assert!((0.0..=map.height() as f32).contains(&p[1]));
        }
        for (a, b) in l.segments() {
            assert!(((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt() <= 1.0 + 1e-4, "{a:?} {b:?}");
        }
    }
    assert_eq!(grid.offsets.last().copied(), Some(grid.entries.len() as u32));
}
