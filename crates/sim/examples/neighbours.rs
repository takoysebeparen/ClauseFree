//! Oracle helper (O11): provinces around a supply hub.
//!
//!   neighbours <id>...            `<id>: <neighbour> ...` in our movement network
//!   neighbours bfs <id> <depth>   `<province> d=<steps from id> terrain=<t> state=<s> infra=<level>` for every
//!                                 province within `depth` steps (breadth first, our network edges)
//!
//! Needs `HOI4_DIR`.

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::process::ExitCode;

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
    let (rules, _report) = Rules::from_game(&db, &map, None);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("bfs") {
        let (Some(start), Some(depth)) =
            (args.get(1).and_then(|s| s.parse::<u32>().ok()), args.get(2).and_then(|s| s.parse::<u32>().ok()))
        else {
            eprintln!("usage: neighbours bfs <id> <depth>");
            return ExitCode::FAILURE;
        };
        let mut state_of = BTreeMap::new();
        for (sid, st) in &db.states.by_id {
            let infra =
                st.history.buildings.state.iter().find(|b| b.building == "infrastructure").map_or(0, |b| b.level);
            for p in &st.provinces {
                state_of.insert(*p, (sid.0, infra));
            }
        }
        let mut dist = BTreeMap::new();
        let mut queue = VecDeque::new();
        dist.insert(ProvinceId(start), 0u32);
        queue.push_back(ProvinceId(start));
        while let Some(p) = queue.pop_front() {
            let d = dist[&p];
            if d >= depth {
                continue;
            }
            let Some(node) = rules.network.nodes.get(&p) else { continue };
            for e in &node.edges {
                if let std::collections::btree_map::Entry::Vacant(slot) = dist.entry(e.to) {
                    slot.insert(d + 1);
                    queue.push_back(e.to);
                }
            }
        }
        let mut rows: Vec<_> = dist.iter().collect();
        rows.sort_by_key(|(p, d)| (**d, p.0));
        for (p, d) in rows {
            let terrain = db.provinces.by_id.get(p).map_or("?", |def| def.terrain.as_str());
            let (s, infra) = state_of.get(p).copied().unwrap_or((0, 0));
            println!("{} d={d} terrain={terrain} state={s} infra={infra}", p.0);
        }
        return ExitCode::SUCCESS;
    }
    for arg in args {
        let Ok(id) = arg.parse::<u32>() else { continue };
        match rules.network.nodes.get(&ProvinceId(id)) {
            Some(node) => {
                let list: Vec<String> = node.edges.iter().map(|e| e.to.0.to_string()).collect();
                println!("{id}: {}", list.join(" "));
            }
            None => println!("{id}: not in the network"),
        }
    }
    ExitCode::SUCCESS
}
