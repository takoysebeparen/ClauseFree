//! Equipment upgrades: `common/units/equipment/upgrades/*.txt`, block `upgrades`.
//!
//! An upgrade has levels (`max_level`); a design sets a level for each upgrade its type lists. Per level, the stats
//! in `add_stats = { ... }` are added and the stat keys written directly in the upgrade (`reliability = -0.015`,
//! `soft_attack = 0.05`) change the stat by that share; the wiki ("Tank designer", read 2026-12-07) shows the second
//! kind as percentages per level ("Reliability: –1.5%"). How these combine with modules is not documented (see
//! `docs/CANON.md`, "Equipment designs"). Costs, requirements and resource thresholds are kept out: research and
//! production do not use them yet.

use std::collections::BTreeMap;

use vfs::Vfs;

use crate::report::{IssueKind, Report};
use crate::source::{Ctx, Fields, Source, evaluation_order};
use crate::types::NumberList;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct UpgradeDef {
    pub name: String,
    pub max_level: Option<i64>,
    /// Stat keys written in the upgrade itself: a share per level.
    pub multiply: NumberList,
    /// `add_stats`: added per level.
    pub add: NumberList,
}

#[derive(Debug, Clone, Default)]
pub struct Upgrades {
    pub by_name: BTreeMap<String, UpgradeDef>,
}

impl Upgrades {
    pub fn get(&self, name: &str) -> Option<&UpgradeDef> {
        self.by_name.get(name)
    }

    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

const DIR: &str = "common/units/equipment/upgrades";
const S: &str = "upgrades.<upgrade>";
/// Keys that are not stats: costs and requirements of research and production.
const DEFERRED: [&str; 5] = ["abbreviation", "cost", "linear_cost", "level_requirements", "resource_cost_thresholds"];

pub fn load(vfs: &Vfs, report: &mut Report) -> Upgrades {
    let mut out = Upgrades::default();
    for file in evaluation_order(vfs.list(DIR).into_iter().filter(|e| e.path.ends_with(".txt")).collect()) {
        let Some(src) = Source::read(vfs, &file.path, report) else { continue };
        parse_file(&src, report, &mut out);
    }
    out
}

pub fn parse_file(src: &Source, report: &mut Report, out: &mut Upgrades) {
    let parsed = src.parse(report);
    let mut ctx = Ctx { src, report };
    let mut top = Fields::new(&parsed.root, "");
    for list in top.take_all("upgrades") {
        let Some(block) = ctx.block(list, "upgrades") else { continue };
        for entry in block.entries() {
            let Some(body) = ctx.block(entry, S) else { continue };
            let mut f = Fields::new(body, S);
            let mut u = UpgradeDef { name: entry.key.text.to_string(), ..Default::default() };
            if let Some(e) = f.take("max_level") {
                u.max_level = ctx.int(e, "upgrades.<upgrade>.max_level");
            }
            for e in f.take_all("add_stats") {
                if let Some(b) = ctx.block(e, "upgrades.<upgrade>.add_stats") {
                    u.add.extend(ctx.numbers(b, "upgrades.<upgrade>.add_stats"));
                }
            }
            f.defer_matching(|k| DEFERRED.contains(&k));
            for e in f.take_matching(|_| true) {
                if let Some(v) = ctx.fixed(e, "upgrades.<upgrade>.<stat>") {
                    u.multiply.push((e.key.text.to_string(), v));
                }
            }
            f.finish(&mut ctx);
            if out.by_name.contains_key(&u.name) {
                ctx.issue(entry.span, S, IssueKind::Redefinition("first"));
            } else {
                out.by_name.insert(u.name.clone(), u);
            }
        }
    }
    top.finish(&mut ctx);
}
