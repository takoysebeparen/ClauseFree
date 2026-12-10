//! Oracle helper (O5): for each line `<from> <to>` on standard input, prints our movement cost of the edge and the
//! hours a division of 4 km/h needs to cross it (oracle O5 model, no modifiers):
//!
//!   <from> <to> cost=<pixels> gap=<infrastructure levels below the maximum in `to`> hours=<hours> adjacent=<yes|no>
//!
//! Needs `HOI4_DIR`. Used to compare with the crossing times read from the game's plain-text saves
//! (`oracle/tools/save_divisions.awk`).

use std::io::BufRead;
use std::path::Path;
use std::process::ExitCode;

use common::Fixed;
use data::provinces::ProvinceId;
use sim::Rules;

fn main() -> ExitCode {
    let Ok(dir) = std::env::var("HOI4_DIR") else {
        eprintln!("set HOI4_DIR to the game directory");
        return ExitCode::FAILURE;
    };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let map = match map::load_province_map(&vfs, &db.provinces) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("province map: {e}");
            return ExitCode::FAILURE;
        }
    };
    let terrain = map::load_indexed_layer(&vfs, map::MapLayer::Terrain).ok();
    let (rules, _report) = Rules::from_game(&db, &map, terrain.as_ref());
    let Some(_) = rules.movement.as_ref() else {
        eprintln!("no movement rules");
        return ExitCode::FAILURE;
    };
    let terrain_bmp = terrain;
    // The game's unit positions (`map/unitstacks.txt`: id;type;x;height;z;...; type 0), z counted from the bottom.
    let height = i64::from(map.ids().height());
    let stacks: std::collections::BTreeMap<u32, (f64, f64)> =
        std::fs::read_to_string(Path::new(&dir).join("map").join("unitstacks.txt"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split(';').collect();
                (f.len() >= 5 && f[1] == "0")
                    .then(|| Some((f[0].parse().ok()?, (f[2].parse().ok()?, f[4].parse().ok()?))))?
            })
            .collect();
    let speed = Fixed::from_int(4);
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let mut parts = line.split_whitespace().filter_map(|s| s.parse::<u32>().ok());
        let (Some(a), Some(b)) = (parts.next(), parts.next()) else { continue };
        let (from, to) = (ProvinceId(a), ProvinceId(b));
        let gap = rules.network.nodes.get(&to).map_or(0, |n| n.infrastructure_gap);
        match rules.network.edge(from, to) {
            Some(edge) => {
                let per_hour = speed.checked_div(Fixed::from_int(sim::movement::SPEED_DIVISOR)).unwrap_or(Fixed::ZERO);
                let hours = edge.cost.checked_div(per_hour).unwrap_or(Fixed::ZERO);
                let centre = |p: ProvinceId| rules.network.nodes.get(&p).map_or((0, 0), |n| n.centre);
                let (ca, cb) = (centre(from), centre(to));
                let terrain = |p: ProvinceId| db.provinces.get(p).map_or("?", |d| d.terrain.as_str());
                // The same line with each pixel's terrain from terrain.bmp (palette index -> graphical terrain ->
                // category -> movement_cost).
                let bmp_cost = |x: i64, y: i64| -> Fixed {
                    let index = terrain_bmp.as_ref().and_then(|t| t.indices.get(x as u32, y as u32).copied());
                    index
                        .and_then(|i| db.terrain.graphical_for_index(i))
                        .and_then(|g| db.terrain.get(&g.category))
                        .and_then(|c| c.movement_cost)
                        .unwrap_or(Fixed::ONE)
                };
                let by_bmp = sim::movement::trace_cost(ca, cb, bmp_cost);
                let stack = |p: ProvinceId, minus_one: bool| {
                    stacks.get(&p.0).map(|&(x, z)| (x.floor() as i64, height - i64::from(minus_one) - z.floor() as i64))
                };
                for minus_one in [false, true] {
                    if let (Some(sa), Some(sb)) = (stack(from, minus_one), stack(to, minus_one)) {
                        print!(
                            "stack{}={:?}->{:?} bmp={} prov={} ",
                            u8::from(minus_one),
                            sa,
                            sb,
                            sim::movement::trace_cost(sa, sb, bmp_cost),
                            sim::movement::trace_cost(sa, sb, |x, y| {
                                let id = map.ids().get(x as u32, y as u32).copied().unwrap_or(0);
                                db.provinces
                                    .get(ProvinceId(id))
                                    .and_then(|d| db.terrain.get(&d.terrain))
                                    .and_then(|c| c.movement_cost)
                                    .unwrap_or(Fixed::ONE)
                            })
                        );
                    }
                }
                if std::env::var("EDGE_PIXELS").is_ok() {
                    sim::movement::trace_cost(ca, cb, |x, y| {
                        let id = map.ids().get(x as u32, y as u32).copied().unwrap_or(0);
                        let index = terrain_bmp.as_ref().and_then(|t| t.indices.get(x as u32, y as u32).copied());
                        let g = index.and_then(|i| db.terrain.graphical_for_index(i));
                        eprintln!(
                            "  ({x},{y}) province {id} {} bmp {:?} {}",
                            terrain(ProvinceId(id)),
                            index,
                            g.map_or("?", |g| g.category.as_str())
                        );
                        Fixed::ONE
                    });
                }
                println!(
                    "{a} {b} cost={} bmp={by_bmp} gap={gap} hours={hours} adjacent=yes centres={:?}->{:?} terrain={}->{}",
                    edge.cost,
                    ca,
                    cb,
                    terrain(from),
                    terrain(to)
                );
            }
            None => println!("{a} {b} cost=0 gap={gap} hours=0 adjacent=no"),
        }
    }
    ExitCode::SUCCESS
}
