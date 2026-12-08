//! Military-industrial organizations (MIOs): `common/military_industrial_organization/organizations/*.txt`.
//!
//! Only what equipment designs need is read: `include`, `equipment_type`, the `initial_trait` (its
//! `limit_to_equipment_type` and `equipment_bonus`) and `delete_included_values`. The rest (trait trees, triggers,
//! research categories, icons, texts) is deferred. Rules from the folder's `_documentation.md`: an organization that
//! `include`s another reuses every part of it, "there are no load order constriction when using include"; an
//! `initial_trait` written in the including organization overrides only the parts it fills ("the rest will keep the
//! original values"); `delete_included_values` empties the parts it names. The initial trait "is unlocked from the
//! start, and the bonuses applies directly". `equipment_type` lists archetypes, equipment categories or equipment
//! groups.

use std::collections::BTreeMap;

use vfs::Vfs;

use crate::report::{IssueKind, Report};
use crate::source::{Ctx, Fields, Source, evaluation_order};
use crate::types::NumberList;

/// The parts of an `initial_trait` designs need; `None` means not written here.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InitialTrait {
    pub limit_to_equipment_type: Option<Vec<String>>,
    pub equipment_bonus: Option<NumberList>,
}

/// One organization as written (before `include` is resolved).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MioDef {
    pub name: String,
    pub include: Option<String>,
    pub equipment_type: Option<Vec<String>>,
    pub initial_trait: Option<InitialTrait>,
    pub delete_included_values: Vec<String>,
}

/// An organization with `include` resolved: what applies to a design it made at the start.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EffectiveMio {
    pub equipment_type: Vec<String>,
    pub limit_to_equipment_type: Vec<String>,
    pub equipment_bonus: NumberList,
}

#[derive(Debug, Clone, Default)]
pub struct Mios {
    pub by_name: BTreeMap<String, MioDef>,
}

impl Mios {
    pub fn get(&self, name: &str) -> Option<&MioDef> {
        self.by_name.get(name)
    }

    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }

    /// `name` with its `include` chain resolved; `None` if it or an included one is missing or the chain is circular.
    pub fn effective(&self, name: &str) -> Option<EffectiveMio> {
        self.resolve(name, 0)
    }

    fn resolve(&self, name: &str, depth: usize) -> Option<EffectiveMio> {
        if depth > 16 {
            return None;
        }
        let own = self.by_name.get(name)?;
        let mut out = match &own.include {
            Some(base) => self.resolve(base, depth + 1)?,
            None => EffectiveMio::default(),
        };
        for deleted in &own.delete_included_values {
            match deleted.as_str() {
                "equipment_type" => out.equipment_type.clear(),
                "initial_trait" => {
                    out.limit_to_equipment_type.clear();
                    out.equipment_bonus.clear();
                }
                _ => {}
            }
        }
        if let Some(types) = &own.equipment_type {
            out.equipment_type = types.clone();
        }
        if let Some(t) = &own.initial_trait {
            if let Some(limit) = &t.limit_to_equipment_type {
                out.limit_to_equipment_type = limit.clone();
            }
            if let Some(bonus) = &t.equipment_bonus {
                out.equipment_bonus = bonus.clone();
            }
        }
        Some(out)
    }
}

const DIR: &str = "common/military_industrial_organization/organizations";
const S: &str = "mio.<organization>";
const DEFERRED: [&str; 13] = [
    "name",
    "icon",
    "background",
    "allowed",
    "visible",
    "available",
    "research_categories",
    "research_bonus",
    "task_capacity",
    "ai_will_do",
    "tree_header_text",
    "trait",
    "add_trait",
];
const DEFERRED_TRAIT_EDITS: [&str; 2] = ["remove_trait", "override_trait"];

pub fn load(vfs: &Vfs, report: &mut Report) -> Mios {
    let mut out = Mios::default();
    for file in evaluation_order(vfs.list(DIR).into_iter().filter(|e| e.path.ends_with(".txt")).collect()) {
        let Some(src) = Source::read(vfs, &file.path, report) else { continue };
        parse_file(&src, report, &mut out);
    }
    out
}

pub fn parse_file(src: &Source, report: &mut Report, out: &mut Mios) {
    let parsed = src.parse(report);
    let mut ctx = Ctx { src, report };
    for entry in parsed.root.entries() {
        let Some(body) = ctx.block(entry, S) else { continue };
        let mut f = Fields::new(body, S);
        let mut m = MioDef { name: entry.key.text.to_string(), ..Default::default() };
        if let Some(e) = f.take("include") {
            m.include = ctx.text(e, "mio.<organization>.include");
        }
        if let Some(e) = f.take("equipment_type") {
            m.equipment_type = Some(ctx.names(e, "mio.<organization>.equipment_type"));
        }
        for e in f.take_all("delete_included_values") {
            m.delete_included_values.extend(ctx.names(e, "mio.<organization>.delete_included_values"));
        }
        if let Some(e) = f.take("initial_trait") {
            const T: &str = "mio.<organization>.initial_trait";
            if let Some(b) = ctx.block(e, T) {
                let mut tf = Fields::new(b, T);
                let mut t = InitialTrait::default();
                if let Some(l) = tf.take("limit_to_equipment_type") {
                    t.limit_to_equipment_type = Some(ctx.names(l, "mio.<organization>.initial_trait.limit"));
                }
                if let Some(eb) = tf.take("equipment_bonus")
                    && let Some(bb) = ctx.block(eb, "mio.<organization>.initial_trait.equipment_bonus")
                {
                    t.equipment_bonus = Some(ctx.numbers(bb, "mio.<organization>.initial_trait.equipment_bonus"));
                }
                tf.defer_matching(|_| true);
                tf.finish(&mut ctx);
                m.initial_trait = Some(t);
            }
        }
        f.defer_matching(|k| DEFERRED.contains(&k) || DEFERRED_TRAIT_EDITS.contains(&k) || k.starts_with("on_"));
        f.finish(&mut ctx);
        if out.by_name.contains_key(&m.name) {
            ctx.issue(entry.span, S, IssueKind::Redefinition("first"));
        } else {
            out.by_name.insert(m.name.clone(), m);
        }
    }
}
