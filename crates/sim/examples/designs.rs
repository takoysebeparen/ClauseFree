//! Prints a country's starting equipment designs and the templates that use them, as ClauseFree computes them, for
//! comparison with the game's designer screens.
//!
//! ```text
//! cargo run --release -p sim --example designs -- TAG [design name filter]
//! ```
//!
//! Needs `HOI4_DIR`.

use std::path::Path;
use std::process::ExitCode;

use data::Tag;
use sim::army::{start_army, start_equipment};
use sim::design::{default_design, design_stats, resolve};

const STATS: [&str; 12] = [
    "maximum_speed",
    "reliability",
    "soft_attack",
    "hard_attack",
    "ap_attack",
    "breakthrough",
    "defense",
    "armor_value",
    "hardness",
    "air_attack",
    "fuel_consumption",
    "build_cost_ic",
];

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(tag) = args.next().and_then(|a| Tag::parse(&a)) else {
        eprintln!("usage: designs TAG [name filter]");
        return ExitCode::FAILURE;
    };
    let filter = args.next().unwrap_or_default();
    let Ok(dir) = std::env::var("HOI4_DIR") else {
        eprintln!("set HOI4_DIR to the game directory");
        return ExitCode::FAILURE;
    };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let has_dlc = |name: &str| db.dlc.iter().any(|d| d == name);
    let Some(start) = db.country_history.get(tag).and_then(|h| h.start(&has_dlc).ok()) else {
        eprintln!("no history for {}", tag.as_str());
        return ExitCode::FAILURE;
    };
    let enabled = start_equipment(&db, &start.technologies).enabled;

    // Designs, as the start creates them (parent version 0 only, which is what the base game uses almost always).
    for v in &start.variants {
        let name = v.name.clone().unwrap_or_default();
        if !name.contains(&filter) {
            continue;
        }
        let created = v.allow_without_tech || enabled.contains(&v.equipment);
        let design = match default_design(&db.equipment, &v.equipment) {
            Ok(parent) => resolve(&parent, v),
            Err(e) => {
                println!("{name} ({}): {e}", v.equipment);
                continue;
            }
        };
        println!("{name} ({}){}", v.equipment, if created { "" } else { " [type not researched: not created]" });
        println!("  modules {:?}", design.modules);
        println!("  upgrades {:?}", design.upgrades);
        match design_stats(&db.equipment, &db.modules, &db.upgrades, &design) {
            Ok(def) => {
                let line: Vec<String> =
                    STATS.iter().filter_map(|k| def.number(k).map(|v| format!("{k} {v}"))).collect();
                println!("  {}", line.join(", "));
            }
            Err(e) => println!("  {e}"),
        }
    }

    // Templates of the country's starting army.
    let army = start_army(&db, &[tag]);
    for t in &army.templates {
        let s = &t.stats;
        println!(
            "template {:?}: soft {} hard {} air {} def {} brk {} pierce {} armor {} hardness {} speed {:?} hp {} org {} \
             width {}",
            t.name,
            s.soft_attack,
            s.hard_attack,
            s.air_attack,
            s.defense,
            s.breakthrough,
            s.piercing,
            s.armor,
            s.hardness,
            s.speed.map(|v| v.to_string()),
            s.hp,
            s.organisation,
            s.combat_width
        );
    }
    for i in &army.issues {
        println!("left out: {i}");
    }
    ExitCode::SUCCESS
}
