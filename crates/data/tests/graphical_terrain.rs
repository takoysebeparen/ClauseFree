//! The graphical terrain table (`terrain = { ... }` in `common/terrain/*.txt`).

use std::path::Path;

use data::report::{IssueKind, Report};
use data::source::Source;
use data::terrain::{self, GraphicalTerrain, Terrain};
use data::{Database, LoadOptions};

fn parse(text: &str) -> (Terrain, Report) {
    let mut report = Report::default();
    let mut t = Terrain::default();
    terrain::parse_file(&Source::from_text("common/terrain/00_terrain.txt", text.to_string()), &mut report, &mut t);
    (t, report)
}

#[test]
fn entries_keep_order_and_repeated_names() {
    let (t, report) = parse(
        "terrain = {\n\
           a = { type = plains color = { 0 } texture = 1 }\n\
           d = { type = desert color = { 3 } texture = 9 }\n\
           d = { type = mountain color = { 11 } texture = 11 perm_snow = yes }\n\
           c = { type = urban color = { 13 } texture = 10 spawn_city = yes }\n\
         }\n",
    );
    assert!(report.issues.is_empty(), "{:?}", report.issues);
    assert_eq!(t.graphical.len(), 4);
    assert_eq!(
        t.graphical[2],
        GraphicalTerrain {
            name: "d".into(),
            category: "mountain".into(),
            index: 11,
            texture: 11,
            spawn_city: false,
            perm_snow: true
        }
    );
    assert!(t.graphical[3].spawn_city);
    assert_eq!(t.graphical_for_index(3).map(|g| g.texture), Some(9));
    assert_eq!(t.graphical_for_index(4), None);
}

#[test]
fn bad_entries_are_reported_not_guessed() {
    let (t, report) = parse(
        "terrain = {\n\
           big = { type = plains color = { 300 } texture = 1 }\n\
           two = { type = plains color = { 1 2 } texture = 1 }\n\
           none = { type = plains texture = 1 }\n\
           ok = { type = plains color = { 5 } texture = 0 extra = 1 }\n\
           dup = { type = forest color = { 5 } texture = 4 }\n\
         }\n",
    );
    assert_eq!(t.graphical.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["ok", "dup"]);
    assert_eq!(t.graphical_for_index(5).map(|g| g.name.as_str()), Some("ok"), "first one wins");
    assert_eq!(report.count(&IssueKind::Missing("type, color and texture")), 3);
    assert_eq!(report.count(&IssueKind::UnknownKey), 1);
    assert_eq!(report.count(&IssueKind::Redefinition("first")), 1);
}

#[test]
fn real_table_is_complete() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, report) = Database::load(&vfs, &LoadOptions::default());
    let g = &db.terrain.graphical;
    println!("{} graphical terrain entries: {:?}", g.len(), g.iter().map(|g| (g.index, g.texture)).collect::<Vec<_>>());
    assert!(!g.is_empty());
    let problems: Vec<_> = report.issues.iter().filter(|i| i.path.starts_with("terrain.terrain")).collect();
    assert!(problems.is_empty(), "{problems:?}");
    // Atlas tiles are 0..16 (4 × 4), except the lake marker 255.
    assert!(g.iter().all(|g| g.texture < 16 || g.texture == 255), "{g:?}");
}
