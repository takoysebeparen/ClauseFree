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
    let (rules, _report) = Rules::from_game(&db, &map);
    let Some(_) = rules.movement.as_ref() else {
        eprintln!("no movement rules");
        return ExitCode::FAILURE;
    };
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
                println!(
                    "{a} {b} cost={} gap={gap} hours={hours} adjacent=yes centres={:?}->{:?} terrain={}->{}",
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
