//! The start chosen by DLC (`CountryHistory::start`: order of battle and technologies): the flow-control shapes of
//! the history files, and the real files (needs `HOI4_DIR` for the last test).

use std::path::Path;

use common::Fixed;
use data::Report;
use data::country_history::{CountryHistories, UnknownTrigger, parse_file};
use data::source::Source;

fn history(text: &str) -> data::country_history::CountryHistory {
    let mut out = CountryHistories::default();
    let mut report = Report::default();
    parse_file(&Source::from_text("history/countries/AAA - Test.txt", text.to_string()), &mut report, &mut out);
    out.by_tag.into_values().next().unwrap_or_else(|| panic!("no history parsed"))
}

fn oob(text: &str, dlc: &[&str]) -> Result<Option<String>, UnknownTrigger> {
    let has = |name: &str| dlc.contains(&name);
    history(text).start_oob(&has)
}

fn some(s: &str) -> Result<Option<String>, UnknownTrigger> {
    Ok(Some(s.to_string()))
}

#[test]
fn plain_and_conditional_set_oob_run_in_order() {
    let text = r#"
        set_oob = "PLAIN"
        if = { limit = { has_dlc = "A" } set_oob = "WITH_A" }
        1939.1.1 = { set_oob = "LATER" }
    "#;
    assert_eq!(oob(text, &[]), some("PLAIN"));
    assert_eq!(oob(text, &["A"]), some("WITH_A"));
    assert_eq!(oob("capital = 1", &[]), Ok(None));
    // An `if` without a limit always runs.
    assert_eq!(oob(r#"if = { set_oob = X }"#, &[]), some("X"));
}

#[test]
fn nested_and_unnested_else_and_any_case() {
    // Nested, upper case (as Austria's file writes it).
    let nested = r#"
        IF = {
            limit = { has_dlc = "A" }
            set_oob = "A1"
            ELSE_IF = { limit = { NOT = { has_dlc = "A" } has_dlc = "B" } set_oob = "B1" }
            ELSE_IF = { limit = { has_dlc = "C" } set_oob = "C1" }
            else = { set_oob = "NONE" }
        }
    "#;
    assert_eq!(oob(nested, &["A", "B"]), some("A1"));
    assert_eq!(oob(nested, &["B"]), some("B1"));
    assert_eq!(oob(nested, &["C"]), some("C1"));
    assert_eq!(oob(nested, &[]), some("NONE"));
    // Unnested.
    let unnested = r#"
        if = { limit = { has_dlc = "A" } set_oob = "A1" }
        else_if = { limit = { has_dlc = "B" } set_oob = "B1" }
        else = { set_oob = "NONE" }
    "#;
    assert_eq!(oob(unnested, &["A", "B"]), some("A1"));
    assert_eq!(oob(unnested, &["B"]), some("B1"));
    assert_eq!(oob(unnested, &[]), some("NONE"));
    // Both: the unnested continuation wins over the nested one.
    let both = r#"
        if = { limit = { has_dlc = "A" } set_oob = "A1" else = { set_oob = "NESTED" } }
        else = { set_oob = "UNNESTED" }
    "#;
    assert_eq!(oob(both, &[]), some("UNNESTED"));
}

#[test]
fn not_is_a_nor_and_ifs_nest() {
    let nor = r#"if = { limit = { NOT = { has_dlc = "A" has_dlc = "B" } } set_oob = "NEITHER" }"#;
    assert_eq!(oob(nor, &[]), some("NEITHER"));
    assert_eq!(oob(nor, &["B"]), Ok(None));
    let or = r#"if = { limit = { OR = { has_dlc = "A" has_dlc = "B" } AND = { has_dlc = "C" } } set_oob = "X" }"#;
    assert_eq!(oob(or, &["B", "C"]), some("X"));
    assert_eq!(oob(or, &["B"]), Ok(None));
    // Czechoslovakia's shape: an `if` inside an `if`.
    let inner = r#"
        if = { limit = { has_dlc = "P" }
            if = { limit = { NOT = { has_dlc = "N" } } set_oob = "P_ONLY" }
            if = { limit = { has_dlc = "N" } set_oob = "P_N" }
        }
        if = { limit = { NOT = { has_dlc = "P" } }
            if = { limit = { has_dlc = "N" } set_oob = "N_ONLY" }
        }
    "#;
    assert_eq!(oob(inner, &["P"]), some("P_ONLY"));
    assert_eq!(oob(inner, &["P", "N"]), some("P_N"));
    assert_eq!(oob(inner, &["N"]), some("N_ONLY"));
    assert_eq!(oob(inner, &[]), Ok(None));
}

#[test]
fn technologies_inside_and_outside_ifs_run_in_order() {
    let text = r#"
        set_technology = { a = 1 popup = no }
        if = { limit = { has_dlc = "N" } set_technology = { b = 1 } }
        else = { set_technology = { c = 1 a = 0 } }
        1939.1.1 = { set_technology = { later = 1 } }
    "#;
    let one = Fixed::ONE;
    let start = |dlc: &[&str]| {
        let has = |name: &str| dlc.contains(&name);
        history(text).start(&has).unwrap_or_else(|e| panic!("{e}")).technologies
    };
    assert_eq!(start(&["N"]), vec![("a".to_string(), one), ("b".to_string(), one)]);
    assert_eq!(start(&[]), vec![("a".to_string(), one), ("c".to_string(), one), ("a".to_string(), Fixed::ZERO)]);
}

#[test]
fn other_triggers_are_unknown_unless_skipped() {
    let text = r#"if = { limit = { has_dlc = "A" tag = AAA } set_oob = X }"#;
    assert_eq!(oob(text, &["A"]), Err(UnknownTrigger("tag".to_string())));
    // AND stops at the first false trigger, so the unknown one is never needed.
    assert_eq!(oob(text, &[]), Ok(None));
}

#[test]
fn real_histories_choose_an_existing_order_of_battle() {
    let Ok(dir) = std::env::var("HOI4_DIR") else { return };
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    println!("{} DLC present: {:?}", db.dlc.len(), db.dlc);
    let has = |name: &str| db.dlc.iter().any(|d| d == name);
    let none = |_: &str| false;
    let mut chosen = 0;
    let mut missing = Vec::new();
    for (tag, h) in &db.country_history.by_tag {
        for (label, dlc) in [("installed", &has as &dyn Fn(&str) -> bool), ("none", &none)] {
            let result = h.start_oob(dlc).unwrap_or_else(|e| panic!("{} with {label} DLC: {e}", tag.as_str()));
            if let Some(name) = result {
                chosen += 1;
                if db.oobs.get(&name).is_none() {
                    missing.push(format!("{} ({label}): {name}", tag.as_str()));
                }
            }
        }
    }
    println!("{chosen} choices; not found: {missing:?}");
    // With no DLC, Germany takes the plain 1936 order of battle; the file chooses `GER_1936_nsb` with No Step Back.
    let ger = data::Tag::parse("GER").and_then(|t| db.country_history.get(t)).unwrap_or_else(|| panic!("GER"));
    assert_eq!(ger.start_oob(&none), Ok(Some("GER_1936".to_string())));
    assert_eq!(ger.start_oob(&|n: &str| n == "No Step Back"), Ok(Some("GER_1936_nsb".to_string())));
}
