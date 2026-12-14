//! Supply on the real game data (needs `HOI4_DIR`, skipped otherwise): oracle O10 (state supply, exact) and O11
//! (hub flow, an approximation), `docs/CANON.md` "State supply" and "Supply hub flow (partial)".

use std::path::Path;

use common::Fixed;
use data::Tag;
use data::provinces::ProvinceId;
use data::states::StateId;
use sim::supply::SupplyRules;
use sim::{Rules, Setup, System, World};

struct Game {
    world: World,
    rules: Rules,
}

fn load() -> Option<Game> {
    let dir = std::env::var("HOI4_DIR").ok()?;
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let world = World::from_database(&db, &Setup { seed: 1, start: None }).unwrap_or_else(|e| panic!("{e}"));
    let map = map::load_province_map(&vfs, &db.provinces).unwrap_or_else(|e| panic!("{e}"));
    let terrain = map::load_indexed_layer(&vfs, map::MapLayer::Terrain).ok();
    let (rules, report) = Rules::from_game(&db, &map, terrain.as_ref());
    assert_eq!(report.supply, None, "the supply defines");
    Some(Game { world, rules })
}

/// The game's screens cut a value to two decimals; this is that cut in hundredths.
fn hundredths(v: Fixed) -> i64 {
    v.raw() / 1000
}

fn supply(game: &Game) -> &SupplyRules {
    game.rules.supply.as_ref().unwrap_or_else(|| panic!("no supply rules"))
}

#[test]
fn state_supply_o10() {
    let Some(game) = load() else { return };
    let sr = supply(&game);
    // (state, infrastructure, population, base value, victory points, total shown to one decimal), all from the
    // supply map mode's tooltips of 1 January 1936 (oracle O10, game rev 0fd124c5).
    let cases: [(u32, i64, i64, i64, i64, i64); 8] = [
        (59, 120, 43, 0, 170, 33),   // Ost-Hannover
        (54, 120, 45, 0, 130, 30),   // Bayreuth (Franconia)
        (763, 90, 38, 0, 70, 20),    // Königsberg
        (51, 120, 110, 0, 115, 35),  // Moselland (Rhineland)
        (1037, 60, 572, 0, 145, 78), // Chongqing
        (100, 30, 2, 0, 25, 6),      // Iceland
        (62, 90, 18, 60, 50, 22),    // Pommern (Front Pomerania): local_supplies 3.0
        (63, 90, 20, 140, 80, 33),   // WestPrussen (Farther Pomerania): local_supplies 7.0
    ];
    for (id, infra, pop, base, vp, total) in cases {
        let state = StateId(id);
        let parts = sr.state_parts(state, false);
        let vps: Fixed = game.rules.territory.provinces[&state]
            .iter()
            .filter_map(|p| game.rules.territory.victory_points.get(p))
            .fold(Fixed::ZERO, |a, points| a + sr.victory_supply(*points));
        assert_eq!(hundredths(parts.infrastructure), infra, "state {id} infrastructure");
        assert_eq!(hundredths(parts.population), pop, "state {id} population");
        assert_eq!(hundredths(parts.base), base, "state {id} base value");
        assert_eq!(hundredths(vps), vp, "state {id} victory points");
        // The line "Total" is shown rounded to one decimal.
        let sum = parts.total() + vps;
        assert_eq!((sum.raw() + 5000) / 10000, total, "state {id} total {}", sum);
    }
}

#[test]
fn division_demand_o10() {
    let Some(game) = load() else { return };
    // The tooltip's "supply required": a motorised infantry division 0.90 and three armoured divisions 4.17, the
    // sum of the battalions' `supply_consumption` times 1.15; Germany's history sets `GER_military_supply_consumption_factor
    // = 0.15` (script layer, not read yet), so the stats alone are 0.785 and 3 x 1.21.
    let stat = |name: &str| {
        game.world
            .templates
            .iter()
            .find(|t| t.owner == Tag::parse("GER").unwrap_or_else(|| panic!("tag")) && t.name == name)
            .map(|t| t.stats.supply_consumption)
            .unwrap_or_else(|| panic!("template {name}"))
    };
    let factor = Fixed::parse("1.15").unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(hundredths(stat("Infanterie-Division (mot.)") * factor), 90);
    assert_eq!(hundredths(stat("Panzer-Division") * Fixed::from_int(3) * factor), 417);
}

#[test]
fn hub_flow_o11() {
    let Some(game) = load() else { return };
    let sr = supply(&game);
    let ger = Tag::parse("GER").unwrap_or_else(|| panic!("tag"));
    assert_eq!(sr.capitals.get(&ger), Some(&ProvinceId(6521)), "Berlin");
    let levels = sr.rail_levels(&game.world, ger, ProvinceId(6521));
    // The tooltips: "Level of railway network 3, Stettin - Berlin" (also Dresden, Magdeburg, Zelov), "2, Rostock - Berlin".
    for (name, p, level) in
        [("Stettin", 6282, 3), ("Dresden", 514, 3), ("Magdeburg", 3522, 3), ("Zelov", 9496, 3), ("Rostock", 321, 2)]
    {
        assert_eq!(levels.get(&ProvinceId(p)), Some(&level), "{name}");
    }
    // A node gives its initial flow plus the railway bonus: Stettin showed 3.82 in its own province.
    assert_eq!(hundredths(sr.node_flow + Fixed::from_int(3) * sr.rail_bonus), 382);
    // The O11 samples: one hub's supply in one province.
    let text =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../oracle/data/o11_hub_samples.tsv"))
            .unwrap_or_else(|e| panic!("samples: {e}"));
    let mut worst = Fixed::ZERO;
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.starts_with("hub\t")) {
        let f: Vec<&str> = line.split('\t').collect();
        let (hub, province, value) = (
            f[1].parse::<u32>().unwrap_or_else(|e| panic!("{e}")),
            f[2].trim_end_matches('*').parse::<u32>().unwrap_or_else(|e| panic!("{e}")),
            Fixed::parse(f[7]).unwrap_or_else(|e| panic!("{e:?}")),
        );
        let tag = *sr
            .capitals
            .iter()
            .find(|(t, p)| p.0 == hub && game.world.province_control.get(*p) == Some(*t))
            .map(|(t, _)| t)
            .unwrap_or_else(|| panic!("hub {hub}"));
        let flow = sr.capital_flow(&game.world, &game.rules, tag);
        let ours = flow.get(&ProvinceId(province)).copied().unwrap_or(Fixed::ZERO);
        let diff = (ours - value).abs();
        println!("hub {hub} province {province}: game {value} ours {ours} diff {diff}");
        if diff > worst {
            worst = diff;
        }
    }
    println!("worst difference {worst}");
    let tolerance = Fixed::parse("0.2").unwrap_or_else(|e| panic!("{e:?}"));
    assert!(worst <= tolerance, "the fitted flow is within 0.2 of every O11 sample (worst {worst})");
}

#[test]
fn supplied_fractions_at_the_start() {
    let Some(mut game) = load() else { return };
    sim::supply::Supplying.run(&mut game.world, &game.rules);
    let mut worst: std::collections::BTreeMap<Tag, (Fixed, usize, usize)> = std::collections::BTreeMap::new();
    for (id, d) in &game.world.divisions {
        let f = game.world.supply.get(id).copied().unwrap_or_else(|| panic!("no fraction for {id}"));
        let e = worst.entry(d.owner).or_insert((Fixed::ONE, 0, 0));
        e.1 += 1;
        if f < Fixed::ONE {
            e.2 += 1;
        }
        if f < e.0 {
            e.0 = f;
        }
    }
    for (t, (w, n, short)) in &worst {
        if *short > 0 {
            println!("{t:?}: {n} divisions, {short} short, worst {w}");
        }
    }
    println!("{} countries with divisions", worst.len());
    // Peace at the start: Germany reaches all its divisions. Overseas and allied divisions of other countries fall
    // short because naval and allied supply are not modelled (`docs/CANON.md`, "Supply hub flow (partial)").
    let ger = Tag::parse("GER").unwrap_or_else(|| panic!("tag"));
    assert_eq!(worst.get(&ger).map(|w| w.2), Some(0));
}

#[test]
fn stored_supply_o12() {
    let Some(mut game) = load() else { return };
    let ger = Tag::parse("GER").unwrap_or_else(|| panic!("tag"));
    let id = *game
        .world
        .divisions
        .iter()
        .find(|(_, d)| d.owner == ger)
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("a German division"));
    // The game's series of a fully supplied German division (oracle O12): date, hours stored, gain an hour.
    let text =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../oracle/data/o12_stored_supply.tsv"))
            .unwrap_or_else(|e| panic!("series: {e}"));
    let fx = |s: &str| Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"));
    let tolerance = fx("0.011");
    let mut hours_done = 0_i64;
    let mut checked = 0;
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.starts_with("date\t")) {
        let f: Vec<&str> = line.split('\t').collect();
        // "1936.1.<day>.<hour>": hours since the start at 12:00 on 1 January.
        let d: Vec<i64> = f[0].split('.').map(|p| p.parse().unwrap_or_else(|e| panic!("{e}"))).collect();
        let offset = (d[2] - 1) * 24 + d[3] - 12;
        while hours_done < offset {
            sim::supply::Supplying.run(&mut game.world, &game.rules);
            hours_done += 1;
        }
        let ours = game.world.supply_store[&id];
        assert!((ours.hours - fx(f[1])).abs() <= tolerance, "{} hours: game {} ours {}", f[0], f[1], ours.hours);
        assert!((ours.gain - fx(f[2])).abs() <= tolerance, "{} gain: game {} ours {}", f[0], f[2], ours.gain);
        checked += 1;
    }
    assert!(checked > 40, "{checked} rows");
}

#[test]
fn the_array_tables_equal_the_reference_on_the_real_map() {
    let Some(game) = load() else { return };
    let sr = supply(&game);
    assert!(!sr.dense.ids.is_empty(), "the arrays are built with the rules");
    let tables = sim::supply::hub_tables(&game.world, &game.rules);
    let mut countries = 0;
    for tag in sr.capitals.keys() {
        let reference = sr.hub_supply(&game.world, &game.rules, *tag);
        assert_eq!(tables.get(tag).cloned().unwrap_or_default(), reference, "{tag:?}");
        if !reference.is_empty() {
            countries += 1;
        }
    }
    assert!(countries > 50, "{countries} countries with hub supply");
}
