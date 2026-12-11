//! Oracle helper (O10): the supply use of the starting divisions of one country, to compare with the supply map
//! mode's tooltip ("Supply required"). `supply_use <TAG>`; needs `HOI4_DIR`.

use std::path::Path;
use std::process::ExitCode;

use data::Tag;
use sim::{Setup, World};

fn main() -> ExitCode {
    let Ok(dir) = std::env::var("HOI4_DIR") else {
        eprintln!("set HOI4_DIR to the game directory");
        return ExitCode::FAILURE;
    };
    let tag = std::env::args().nth(1).unwrap_or_else(|| "GER".to_string());
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let Ok(world) = World::from_database(&db, &Setup::default()) else {
        eprintln!("cannot build the world");
        return ExitCode::FAILURE;
    };
    let Some(tag) = Tag::parse(&tag) else {
        eprintln!("bad tag");
        return ExitCode::FAILURE;
    };
    for (id, d) in &world.divisions {
        if d.owner != tag {
            continue;
        }
        let t = &world.templates[d.template.0 as usize];
        println!(
            "{} {:?} template {:?} supply_consumption {} location {}",
            id.0, d.name, t.name, t.stats.supply_consumption, d.location.0
        );
    }
    ExitCode::SUCCESS
}
