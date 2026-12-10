//! Country history: `history/countries/*.txt`, one file per country, named `<TAG> - <name>.txt`.
//!
//! The whole file is an effect block run for the country at game start, with dated blocks (`1939.1.1 = { ... }`)
//! run at their date. This module reads the *plain* top-level effects that set up the start (capital, OOB, research
//! slots, technologies, politics, ideas, characters, ...) as data; everything else (`if`, variables, scopes, other
//! effects) is deferred to the script VM, like the history of states. Because effects run in order, a plain value
//! written twice is taken from the last one (the effects documentation describes `set_oob` as "replacing any
//! previously registered OOB"), and an `if` elsewhere in the file may still change it when the script VM runs.
//!
//! The tag is the first three characters of the file name. Source: every base game file starts with the tag, two of
//! them with an irregular separator (`HBC  - Hebei-Chahar.txt`, `KLT -Kalat.txt`); see `docs/CANON.md`,
//! "Country history".
//!
//! Effect shapes: `documentation/effects_documentation.md` (`set_politics`, `set_popularities`, `set_oob`,
//! `set_research_slots`, `recruit_character`, `set_grand_doctrine`, `set_sub_doctrine`, `set_fuel_ratio`).
//!
//! **The starting order of battle, technologies and equipment designs** are the exception to "plain effects only":
//! many countries choose them by DLC (`if = { limit = { has_dlc = "No Step Back" } set_oob = "GER_1936_nsb"
//! set_technology = {...} create_equipment_variant = {...} }`), so the top-level `set_oob`, `set_technology` and
//! `create_equipment_variant` effects and the `if` chains that contain one are kept as
//! [`CountryHistory::start_script`] and run by [`CountryHistory::start`]. Flow control as the wiki describes it ("Effect", "Triggers", read 2026-12-07): an
//! `if` without `limit` is always true; `else_if` and `else` continue the chain either inside the preceding `if` /
//! `else_if` ("nested") or right after it ("unnested"), and where both exist the unnested ones are used; in a limit
//! the triggers are joined by AND, `OR` is true if any is, `NOT` if none is (a NOR), evaluation stops at the first
//! deciding trigger. Guess: the keys `if`, `else_if`, `else`, `limit`, `AND`, `OR`, `NOT` are read without regard to
//! case (the files write `IF`, `ELSE_IF` as well). Only `has_dlc` is understood as a trigger; any other one makes
//! the result unknown ([`UnknownTrigger`]).

use std::collections::BTreeMap;

use clausewitz::{Block, Entry};
use common::Fixed;
use vfs::Vfs;

use crate::report::{IssueKind, Report};
use crate::source::{Ctx, Fields, Source, evaluation_order};
use crate::states::StateId;
use crate::types::{Date, NumberList, Tag};

/// `set_politics = { ruling_party = X last_election = D election_frequency = N elections_allowed = yes }`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Politics {
    pub ruling_party: Option<String>,
    pub last_election: Option<Date>,
    /// Months between elections.
    pub election_frequency: Option<i64>,
    pub elections_allowed: Option<bool>,
    /// `name` / `long_name`: localisation keys that rename the ruling party.
    pub name: Option<String>,
    pub long_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CountryHistory {
    pub tag: Option<Tag>,
    pub file: String,
    pub capital: Option<StateId>,
    /// `oob` / `set_oob`: the OOB file (stem) loaded at game start.
    pub oob: Option<String>,
    pub research_slots: Option<i64>,
    pub convoys: Option<i64>,
    pub stability: Option<Fixed>,
    pub war_support: Option<Fixed>,
    pub fuel_ratio: Option<Fixed>,
    pub starting_train_buffer: Option<Fixed>,
    /// `set_technology = { <tech> = 1 }`, every block in order; `popup = no` is not a technology and is dropped.
    pub technologies: NumberList,
    pub politics: Option<Politics>,
    /// `set_popularities = { <ideology> = N }` (the last one; the documentation says unnamed ideologies get 0).
    pub popularities: NumberList,
    /// `add_ideas`, in order.
    pub ideas: Vec<String>,
    /// `recruit_character`, in order.
    pub characters: Vec<String>,
    pub grand_doctrines: Vec<String>,
    pub sub_doctrines: Vec<String>,
    /// Dated blocks, applied by the script VM at their date. Only the dates are kept.
    pub dated: Vec<Date>,
    /// The undated top-level effects that set the orders of battle (land, air, naval) or technologies, with the `if`
    /// chains around them, in file order (see the module documentation).
    pub start_script: Vec<StartEffect>,
}

/// A trigger in the `limit` of an `if` of the [`CountryHistory::start_script`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartTrigger {
    /// `has_dlc = "<name>"`.
    HasDlc(String),
    /// `is_tutorial = yes/no`: a game started from the menu is not the tutorial, so `is_tutorial = no` holds.
    IsTutorial(bool),
    And(Vec<StartTrigger>),
    Or(Vec<StartTrigger>),
    /// True when none of them is.
    Not(Vec<StartTrigger>),
    /// Any other trigger, by its key: its value is not known before the script VM runs.
    Other(String),
}

/// One branch of an `if` chain: the `if`, an `else_if` or the `else` (whose limit is empty, so always true).
#[derive(Debug, Clone, PartialEq)]
pub struct StartBranch {
    /// Joined by AND; empty is true.
    pub limit: Vec<StartTrigger>,
    pub body: Vec<StartEffect>,
}

/// An effect of the start that the simulation needs before the script VM exists.
#[derive(Debug, Clone, PartialEq)]
pub enum StartEffect {
    /// `oob` / `OOB` / `set_oob = <name>`.
    SetOob(String),
    /// `set_technology = { <tech> = <level> ... }` (`popup = no` dropped).
    SetTechnology(NumberList),
    /// `create_equipment_variant = { ... }`.
    CreateVariant(VariantDef),
    /// `set_air_oob = <name>`.
    SetAirOob(String),
    /// `set_naval_oob = <name>`.
    SetNavalOob(String),
    /// `add_equipment_production = { ... }` (in the `instant_effect` of orders of battle).
    AddProduction(ProductionDef),
    /// An `if` chain: the first branch whose limit holds runs.
    If(Vec<StartBranch>),
}

/// `add_equipment_production` (`documentation/effects_documentation.md`): "Creates a new production line for the input
/// equipment". Every field but the equipment type is optional.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProductionDef {
    /// `equipment = { type = ... }`.
    pub equipment: String,
    /// `equipment = { creator = ... }`.
    pub creator: Option<String>,
    /// `equipment = { version_name = ... }`: a design (variant) of the type.
    pub version_name: Option<String>,
    pub requested_factories: Option<i64>,
    /// `progress`: a share of one unit's production cost (oracle O8).
    pub progress: Option<Fixed>,
    /// `efficiency`: of every factory slot, in percent (oracle O8; the documentation's example writes `0.1`).
    pub efficiency: Option<Fixed>,
    /// `amount`: how many units to make (the save writes `amount=-1` for lines without one).
    pub amount: Option<i64>,
    /// `industrial_manufacturer = mio:<organization>`, without the prefix.
    pub manufacturer: Option<String>,
}

/// `create_equipment_variant` (`documentation/effects_documentation.md`): a design of an equipment type with modules
/// and upgrade levels. Only what stats need is kept (not `name_group`, `model`, `icon`, `role_icon_index`,
/// `mark_older_equipment_obsolete`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VariantDef {
    /// `name`, optional in the documentation.
    pub name: Option<String>,
    /// `type`: an equipment type, not an archetype.
    pub equipment: String,
    /// `parent_version`, "Default 0. If not found the default variant will be used".
    pub parent_version: i64,
    /// `allow_without_tech`: "create the variant even if the type hasn't been unlocked yet".
    pub allow_without_tech: bool,
    pub obsolete: bool,
    /// `design_team = mio:<organization>` ("Optional. accepts mio:token, variable or keyword"); only the `mio:` form
    /// is kept, without the prefix.
    pub design_team: Option<String>,
    /// `upgrades = { <upgrade> = <level> }`; levels not written are inherited from the parent.
    pub upgrades: Vec<(String, i64)>,
    /// `modules = { <slot> = <module or empty> }`; slots not written are inherited from the parent.
    pub modules: Vec<(String, String)>,
}

/// What running the [`CountryHistory::start_script`] gives.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StartState {
    /// The last order of battle set.
    pub oob: Option<String>,
    /// Every `set_technology` entry run, in order (a later entry for the same technology wins).
    pub technologies: NumberList,
    /// Every `create_equipment_variant` run, in order.
    pub variants: Vec<VariantDef>,
    /// The last air order of battle set.
    pub air_oob: Option<String>,
    /// The last naval order of battle set.
    pub naval_oob: Option<String>,
    /// Every `add_equipment_production` run, in order.
    pub production: Vec<ProductionDef>,
}

/// A trigger that only the script VM can evaluate decided an order of battle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownTrigger(pub String);

impl std::fmt::Display for UnknownTrigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the trigger `{}` cannot be evaluated yet", self.0)
    }
}

impl StartTrigger {
    /// The trigger's value when `has_dlc(name)` tells which DLC are present.
    pub fn eval(&self, has_dlc: &dyn Fn(&str) -> bool) -> Result<bool, UnknownTrigger> {
        match self {
            StartTrigger::HasDlc(name) => Ok(has_dlc(name)),
            StartTrigger::IsTutorial(yes) => Ok(!*yes),
            StartTrigger::And(list) => all(list, has_dlc),
            StartTrigger::Or(list) => {
                for t in list {
                    if t.eval(has_dlc)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            StartTrigger::Not(list) => {
                for t in list {
                    if t.eval(has_dlc)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            StartTrigger::Other(key) => Err(UnknownTrigger(key.clone())),
        }
    }
}

/// AND of `list`, stopping at the first false trigger.
pub(crate) fn all(list: &[StartTrigger], has_dlc: &dyn Fn(&str) -> bool) -> Result<bool, UnknownTrigger> {
    for t in list {
        if !t.eval(has_dlc)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Runs start effects (a country history's [`CountryHistory::start_script`], an order of battle's `instant_effect`)
/// with `has_dlc(name)` telling which DLC are present.
pub fn run_start_effects(
    effects: &[StartEffect],
    has_dlc: &dyn Fn(&str) -> bool,
) -> Result<StartState, UnknownTrigger> {
    fn run(
        effects: &[StartEffect],
        has_dlc: &dyn Fn(&str) -> bool,
        state: &mut StartState,
    ) -> Result<(), UnknownTrigger> {
        for effect in effects {
            match effect {
                StartEffect::SetOob(name) => state.oob = Some(name.clone()),
                StartEffect::SetTechnology(list) => state.technologies.extend(list.iter().cloned()),
                StartEffect::CreateVariant(v) => state.variants.push(v.clone()),
                StartEffect::SetAirOob(name) => state.air_oob = Some(name.clone()),
                StartEffect::SetNavalOob(name) => state.naval_oob = Some(name.clone()),
                StartEffect::AddProduction(p) => state.production.push(p.clone()),
                StartEffect::If(branches) => {
                    for b in branches {
                        if all(&b.limit, has_dlc)? {
                            run(&b.body, has_dlc, state)?;
                            break;
                        }
                    }
                }
            }
        }
        Ok(())
    }
    let mut state = StartState::default();
    run(effects, has_dlc, &mut state)?;
    Ok(state)
}

impl CountryHistory {
    /// Runs the [`CountryHistory::start_script`] ([`run_start_effects`]).
    pub fn start(&self, has_dlc: &dyn Fn(&str) -> bool) -> Result<StartState, UnknownTrigger> {
        run_start_effects(&self.start_script, has_dlc)
    }

    /// The order of battle the country starts with: [`CountryHistory::start`]'s.
    pub fn start_oob(&self, has_dlc: &dyn Fn(&str) -> bool) -> Result<Option<String>, UnknownTrigger> {
        self.start(has_dlc).map(|s| s.oob)
    }
}

fn is_oob_key(key: &str) -> bool {
    matches!(key, "oob" | "OOB" | "set_oob")
}

fn is_continuation(key: &str) -> bool {
    key.eq_ignore_ascii_case("else_if") || key.eq_ignore_ascii_case("else")
}

/// The start effects of `block`, in order. `else_if` / `else` entries directly inside are not effects of this block
/// (they continue the enclosing chain) and are skipped.
pub(crate) fn start_effects(block: &Block<'_>) -> Vec<StartEffect> {
    let entries: Vec<&Entry<'_>> = block.entries().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(e) = entries.get(i) {
        let key = e.key.text;
        i += 1;
        if is_oob_key(key) {
            if let Some(s) = e.value.as_scalar() {
                out.push(StartEffect::SetOob(s.unescaped().into_owned()));
            }
        } else if key == "set_air_oob" || key == "set_naval_oob" {
            if let Some(s) = e.value.as_scalar() {
                let name = s.unescaped().into_owned();
                out.push(if key == "set_air_oob" {
                    StartEffect::SetAirOob(name)
                } else {
                    StartEffect::SetNavalOob(name)
                });
            }
        } else if key == "set_technology" {
            if let Some(b) = e.value.as_block() {
                out.push(StartEffect::SetTechnology(technology_levels(b)));
            }
        } else if key == "create_equipment_variant" {
            if let Some(v) = e.value.as_block().and_then(variant_def) {
                out.push(StartEffect::CreateVariant(v));
            }
        } else if key == "add_equipment_production" {
            if let Some(p) = e.value.as_block().and_then(production_def) {
                out.push(StartEffect::AddProduction(p));
            }
        } else if key.eq_ignore_ascii_case("if") {
            let mut branches = branch_chain(e, false);
            let mut unnested = Vec::new();
            while let Some(next) = entries.get(i).filter(|n| is_continuation(n.key.text)) {
                unnested.extend(branch_chain(next, next.key.text.eq_ignore_ascii_case("else")));
                i += 1;
                if next.key.text.eq_ignore_ascii_case("else") {
                    break;
                }
            }
            if !unnested.is_empty() {
                // Where both forms exist, the unnested continuations are used (wiki).
                branches.truncate(1);
                branches.extend(unnested);
            }
            if branches.iter().any(|b| !b.body.is_empty()) {
                out.push(StartEffect::If(branches));
            }
        }
    }
    out
}

/// A `create_equipment_variant` block; `None` without a `type`.
fn variant_def(block: &Block<'_>) -> Option<VariantDef> {
    let text = |key: &str| {
        block.entries().filter(|e| e.key.text == key).filter_map(|e| e.value.as_scalar()).last().map(|s| s.unescaped())
    };
    let yes = |key: &str| text(key).is_some_and(|v| v == "yes");
    let pairs = |key: &str| -> Vec<(String, String)> {
        block
            .entries()
            .filter(|e| e.key.text == key)
            .filter_map(|e| e.value.as_block())
            .flat_map(|b| b.entries())
            .filter_map(|e| Some((e.key.text.to_string(), e.value.as_scalar()?.unescaped().into_owned())))
            .collect()
    };
    Some(VariantDef {
        name: text("name").map(|n| n.into_owned()),
        equipment: text("type")?.into_owned(),
        parent_version: text("parent_version").and_then(|v| v.parse().ok()).unwrap_or(0),
        allow_without_tech: yes("allow_without_tech"),
        obsolete: yes("obsolete"),
        design_team: text("design_team").and_then(|t| t.strip_prefix("mio:").map(str::to_string)),
        upgrades: pairs("upgrades").into_iter().filter_map(|(k, v)| Some((k, v.parse().ok()?))).collect(),
        modules: pairs("modules"),
    })
}

/// An `add_equipment_production` block; `None` without an equipment type.
fn production_def(block: &Block<'_>) -> Option<ProductionDef> {
    fn text<'a>(block: &'a Block<'_>, key: &str) -> Option<std::borrow::Cow<'a, str>> {
        block.entries().filter(|e| e.key.text == key).filter_map(|e| e.value.as_scalar()).last().map(|s| s.unescaped())
    }
    let number = |key: &str| text(block, key).and_then(|v| Fixed::parse(&v).ok());
    let equipment = block.entries().filter(|e| e.key.text == "equipment").filter_map(|e| e.value.as_block()).last()?;
    Some(ProductionDef {
        equipment: text(equipment, "type")?.into_owned(),
        creator: text(equipment, "creator").map(|c| c.into_owned()),
        version_name: text(equipment, "version_name").map(|c| c.into_owned()),
        requested_factories: number("requested_factories").map(|n| n.trunc()),
        progress: number("progress"),
        efficiency: number("efficiency"),
        amount: number("amount").map(|n| n.trunc()),
        manufacturer: text(block, "industrial_manufacturer").and_then(|t| t.strip_prefix("mio:").map(str::to_string)),
    })
}

/// `<tech> = <level>` entries of a `set_technology` block whose value is a number; `popup = no` is not one.
fn technology_levels(block: &Block<'_>) -> NumberList {
    block
        .entries()
        .filter(|e| e.key.text != "popup")
        .filter_map(|e| {
            let s = e.value.as_scalar().filter(|s| !s.quoted)?;
            Some((e.key.text.to_string(), Fixed::parse(s.text).ok()?))
        })
        .collect()
}

/// The branch of an `if`, `else_if` or `else` entry, followed by the branches nested in it.
fn branch_chain(entry: &Entry<'_>, is_else: bool) -> Vec<StartBranch> {
    let Some(block) = entry.value.as_block() else { return Vec::new() };
    let limit = if is_else {
        Vec::new()
    } else {
        block
            .entries()
            .filter(|e| e.key.text.eq_ignore_ascii_case("limit"))
            .filter_map(|e| e.value.as_block())
            .flat_map(triggers)
            .collect()
    };
    let mut chain = vec![StartBranch { limit, body: start_effects(block) }];
    for nested in block.entries().filter(|e| is_continuation(e.key.text)) {
        chain.extend(branch_chain(nested, nested.key.text.eq_ignore_ascii_case("else")));
    }
    chain
}

pub(crate) fn triggers(block: &Block<'_>) -> Vec<StartTrigger> {
    block
        .entries()
        .map(|e| {
            let key = e.key.text;
            let nested = || e.value.as_block().map(triggers).unwrap_or_default();
            if key.eq_ignore_ascii_case("is_tutorial") {
                match e.value.as_scalar().map(|s| s.text) {
                    Some("yes") => StartTrigger::IsTutorial(true),
                    Some("no") => StartTrigger::IsTutorial(false),
                    _ => StartTrigger::Other(key.to_string()),
                }
            } else if key.eq_ignore_ascii_case("has_dlc") {
                match e.value.as_scalar() {
                    Some(s) => StartTrigger::HasDlc(s.unescaped().into_owned()),
                    None => StartTrigger::Other(key.to_string()),
                }
            } else if key.eq_ignore_ascii_case("and") {
                StartTrigger::And(nested())
            } else if key.eq_ignore_ascii_case("or") {
                StartTrigger::Or(nested())
            } else if key.eq_ignore_ascii_case("not") {
                StartTrigger::Not(nested())
            } else {
                StartTrigger::Other(key.to_string())
            }
        })
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct CountryHistories {
    pub by_tag: BTreeMap<Tag, CountryHistory>,
}

impl CountryHistories {
    pub fn get(&self, tag: Tag) -> Option<&CountryHistory> {
        self.by_tag.get(&tag)
    }

    pub fn len(&self) -> usize {
        self.by_tag.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_tag.is_empty()
    }
}

const DIR: &str = "history/countries";
const S: &str = "country_history";

/// The tag a history file belongs to: the first three characters of its name.
pub fn tag_of_file(path: &str) -> Option<Tag> {
    let name = path.rsplit('/').next().unwrap_or(path);
    Tag::parse(name.get(..3)?)
}

pub fn load(vfs: &Vfs, report: &mut Report) -> CountryHistories {
    let mut out = CountryHistories::default();
    for file in evaluation_order(vfs.list(DIR).into_iter().filter(|e| e.path.ends_with(".txt")).collect()) {
        let Some(src) = Source::read(vfs, &file.path, report) else { continue };
        parse_file(&src, report, &mut out);
    }
    out
}

/// Reads one file. A second file for a tag that already has one is reported and the first kept (evaluation order).
pub fn parse_file(src: &Source, report: &mut Report, out: &mut CountryHistories) {
    let Some(tag) = tag_of_file(&src.path) else {
        report.push(&src.path, 0, S, IssueKind::InvalidValue("a file name starting with a country tag"));
        return;
    };
    if out.by_tag.contains_key(&tag) {
        report.push(&src.path, 0, S, IssueKind::Redefinition("first"));
        return;
    }
    let parsed = src.parse(report);
    let mut ctx = Ctx { src, report };
    let h = parse_history(tag, &parsed.root, &mut ctx);
    out.by_tag.insert(tag, h);
}

/// The last of several entries (effects run in order), each read with `read`.
fn last<T>(entries: Vec<&Entry<'_>>, mut read: impl FnMut(&Entry<'_>) -> Option<T>) -> Option<T> {
    entries.into_iter().filter_map(&mut read).last()
}

fn parse_history(tag: Tag, root: &Block<'_>, ctx: &mut Ctx<'_, '_>) -> CountryHistory {
    let mut f = Fields::new(root, S);
    let mut h = CountryHistory { tag: Some(tag), file: ctx.src.path.clone(), ..Default::default() };
    h.capital = last(f.take_all("capital"), |e| ctx.u32(e, "country_history.capital").map(StateId));
    // `OOB` (upper case) is written in two base game files; read as `oob` (see `docs/CANON.md`, "Country history").
    let oobs = f.take_entries(|e| is_oob_key(e.key.text));
    h.oob = last(oobs, |e| ctx.text(e, "country_history.oob"));
    h.start_script = start_effects(root);
    h.research_slots = last(f.take_all("set_research_slots"), |e| ctx.int(e, "country_history.set_research_slots"));
    h.convoys = last(f.take_all("set_convoys"), |e| ctx.int(e, "country_history.set_convoys"));
    h.starting_train_buffer =
        last(f.take_all("starting_train_buffer"), |e| ctx.fixed(e, "country_history.starting_train_buffer"));
    h.stability = last(f.take_all("set_stability"), |e| ctx.fixed(e, "country_history.set_stability"));
    h.war_support = last(f.take_all("set_war_support"), |e| ctx.fixed(e, "country_history.set_war_support"));
    h.fuel_ratio = last(f.take_all("set_fuel_ratio"), |e| ctx.fixed(e, "country_history.set_fuel_ratio"));
    for e in f.take_all("set_technology") {
        const P: &str = "country_history.set_technology";
        let Some(b) = ctx.block(e, P) else { continue };
        let mut tf = Fields::new(b, P);
        // `popup = no`: do not show the research notification (one file).
        if let Some(p) = tf.take("popup") {
            ctx.bool(p, "country_history.set_technology.popup");
        }
        for t in tf.take_matching(|_| true) {
            if let Some(v) = ctx.fixed(t, "country_history.set_technology.<technology>") {
                h.technologies.push((t.key.text.to_string(), v));
            }
        }
        tf.finish(ctx);
    }
    h.politics = last(f.take_all("set_politics"), |e| parse_politics(e, ctx));
    h.popularities = last(f.take_all("set_popularities"), |e| {
        const P: &str = "country_history.set_popularities";
        let b = ctx.block(e, P)?;
        // Values may be variables set earlier in the file (`democratic = PER_democratic_popularity`); then the result
        // is only known to the script VM, and the plain value is unknown (empty).
        let numeric = |e: &Entry<'_>| e.value.as_scalar().is_some_and(|s| !s.quoted && Fixed::parse(s.text).is_ok());
        if b.entries().any(|e| e.value.as_scalar().is_some() && !numeric(e)) {
            ctx.issue(e.span, "country_history.set_popularities (variables)", IssueKind::Deferred);
            return Some(Vec::new());
        }
        Some(ctx.numbers(b, P))
    })
    .unwrap_or_default();
    for e in f.take_all("add_ideas") {
        h.ideas.extend(ctx.names(e, "country_history.add_ideas"));
    }
    for (key, slot) in [
        ("recruit_character", &mut h.characters),
        ("set_grand_doctrine", &mut h.grand_doctrines),
        ("set_sub_doctrine", &mut h.sub_doctrines),
    ] {
        for e in f.take_all(key) {
            slot.extend(ctx.text(e, &format!("{S}.{key}")));
        }
    }
    for e in f.take_matching(|k| Date::parse(k).is_some()) {
        if let Some(date) = Date::parse(e.key.text) {
            h.dated.push(date);
        }
        ctx.issue(e.span, "country_history.<date>", IssueKind::Deferred);
    }
    // The rest are effects, conditions and scope changes, run by the script VM.
    f.defer_matching(|_| true);
    f.finish(ctx);
    h
}

fn parse_politics(entry: &Entry<'_>, ctx: &mut Ctx<'_, '_>) -> Option<Politics> {
    const P: &str = "country_history.set_politics";
    let b = ctx.block(entry, P)?;
    let mut f = Fields::new(b, P);
    let mut p = Politics::default();
    for (key, slot) in [("ruling_party", &mut p.ruling_party), ("name", &mut p.name), ("long_name", &mut p.long_name)] {
        if let Some(e) = f.take(key) {
            *slot = ctx.text(e, &format!("{P}.{key}"));
        }
    }
    if let Some(e) = f.take("last_election")
        && let Some(text) = ctx.text(e, "country_history.set_politics.last_election")
    {
        p.last_election = Date::parse(&text);
        if p.last_election.is_none() {
            ctx.issue(e.value.span(), "country_history.set_politics.last_election", IssueKind::InvalidValue("a date"));
        }
    }
    if let Some(e) = f.take("election_frequency") {
        p.election_frequency = ctx.int(e, "country_history.set_politics.election_frequency");
    }
    if let Some(e) = f.take("elections_allowed") {
        p.elections_allowed = ctx.bool(e, "country_history.set_politics.elections_allowed");
    }
    f.finish(ctx);
    Some(p)
}
