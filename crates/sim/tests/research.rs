//! Research on the real game data: the defines are read, countries start with their history's technologies and
//! slots, and the availability rules follow the technology files. The numbers are not measured in the game yet (see
//! `docs/CANON.md`, "Research"). Needs `HOI4_DIR`; skipped without it.

use std::path::Path;

use common::Fixed;
use data::Tag;
use sim::research::Blocked;
use sim::time::GameTime;
use sim::{Rules, Setup, World};

fn f(s: &str) -> Fixed {
    Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
}

fn tag(s: &str) -> Tag {
    Tag::parse(s).unwrap_or_else(|| panic!("tag {s}"))
}

#[test]
fn research_on_game_data() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let map = map::load_province_map(&vfs, &db.provinces).unwrap_or_else(|e| panic!("{e}"));
    let terrain = map::load_indexed_layer(&vfs, map::MapLayer::Terrain).ok();
    let (rules, report) = Rules::from_game(&db, &map, terrain.as_ref());
    assert_eq!(report.research, None);
    let r = rules.research.as_ref().unwrap_or_else(|| panic!("research rules"));
    assert_eq!(
        (r.base_days, r.year_ahead_penalty, r.saved_days_max, r.min_speed),
        (f("110"), f("2"), f("30"), f("0.1"))
    );

    let world = World::from_database(&db, &Setup::default()).unwrap_or_else(|e| panic!("{e}"));
    // `set_research_slots = 3` (Poland) and `= 4` (Germany; its `= 5` is in the 1939 block); Afghanistan sets none.
    assert_eq!(world.research[&tag("POL")].slots.len(), 3);
    assert_eq!(world.research[&tag("GER")].slots.len(), 4);
    assert_eq!(world.research[&tag("AFG")].slots.len(), 2, "NCountry.BASE_RESEARCH_SLOTS");

    let pol = &world.research[&tag("POL")];
    assert!(pol.known.contains("infantry_weapons1"));
    // infantry_weapons1 leads to infantry_weapons2 (research_cost 1.5, start_year 1938).
    assert_eq!(pol.can_start(r, "infantry_weapons2"), Ok(()));
    assert_eq!(pol.can_start(r, "infantry_weapons1"), Err(Blocked::AlreadyKnown));
    // Two years ahead at the start (1 January 1936, 12:00, 12 hours less): just over a fifth of a point a day;
    // none from 1938.
    let iw2 = &r.techs["infantry_weapons2"];
    assert_eq!(iw2.cost, f("1.5"));
    assert_eq!(iw2.parents, ["infantry_weapons1"]);
    assert_eq!(r.daily_points(iw2, Fixed::ZERO, world.time), f("0.2001"));
    let in_1938 = GameTime(1938 * sim::time::HOURS_PER_YEAR);
    assert_eq!(r.daily_points(iw2, Fixed::ZERO, in_1938), Fixed::ONE);
    assert_eq!(r.points_needed(iw2), f("165"));

    // Technologies behind an `allow` trigger wait for the script VM.
    let allowed = db.technologies.list.iter().filter(|t| t.has_script("allow")).count();
    assert!(allowed > 100, "{allowed}");
    assert!(db.technologies.list.iter().filter(|t| t.has_script("allow")).all(|t| !r.techs[&t.name].selectable));
    // `naval_folder` is `available` only without Man the Guns: its technologies are hidden when it is installed, and
    // those of `mtgnavalfolder` shown.
    let mtg = db.dlc.iter().any(|d| d == "Man the Guns");
    assert_eq!(r.techs["early_battlecruiser"].selectable, !mtg);
    assert_eq!(r.techs["basic_ship_hull_light"].selectable, mtg, "basic_ship_hull_light");
}
