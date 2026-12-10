//! Oracle helper (O8): prints, per country, the military production lines its orders of battle open at the start,
//! counting the designs we leave out, one line per country:
//!
//!   <TAG> lines=<ours> designs=<land and air designs left out> other=<other lines left out, not naval>
//!
//! Needs `HOI4_DIR`. Compare with the start save (`oracle/tools/save_production.awk`).

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

use sim::production::{ProductionRules, start_production};

fn main() -> ExitCode {
    let Ok(dir) = std::env::var("HOI4_DIR") else {
        eprintln!("set HOI4_DIR to the game directory");
        return ExitCode::FAILURE;
    };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let rules = match ProductionRules::from_database(&db) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    // The countries that exist at the start: those owning a state.
    let world = match sim::World::from_database(&db, &sim::Setup::default()) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let countries: Vec<data::Tag> = world.countries.iter().copied().filter(|t| world.owns_a_state(*t)).collect();
    let (production, issues) = start_production(&db, &rules, &countries);
    let mut left_out: BTreeMap<data::Tag, (usize, usize)> = BTreeMap::new();
    for issue in issues.iter().filter(|i| !i.oob.to_lowercase().contains("naval")) {
        let entry = left_out.entry(issue.country).or_default();
        if issue.reason.starts_with("a design") {
            entry.0 += 1;
        } else {
            entry.1 += 1;
            eprintln!("{} {} {}: {}", issue.country, issue.oob, issue.equipment, issue.reason);
        }
    }
    for (tag, country) in &production {
        let (designs, other) = left_out.get(tag).copied().unwrap_or_default();
        if !country.lines.is_empty() || designs + other > 0 {
            println!("{tag} lines={} designs={designs} other={other}", country.lines.len());
        }
    }
    ExitCode::SUCCESS
}
