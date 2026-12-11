//! Research: technologies researched in a country's slots, day by day (milestone M8).
//!
//! **Measured by oracle O8** (the research screen and plain-text saves, `oracle/README.md`; `docs/CANON.md`,
//! "Research"): progress is kept in research points, the game's own unit (days at normal speed), and the
//! ahead-of-time days the screen showed for four technologies come out one day longer in our daily count. Sources: the
//! defines (`NTechnology`: `BASE_TECH_COST = 110` "Base cost for a tech. multiplied with tech cost and ahead of time
//! penalties", `BASE_YEAR_AHEAD_PENALTY_FACTOR = 2`, `BASE_RESEARCH_POINTS_SAVED = 30` "Base amount of research points
//! a country can save per slot", `MIN_RESEARCH_SPEED = 0.1`; `NCountry.BASE_RESEARCH_SLOTS = 2`, read by
//! [`crate::World::from_database`]), the technology
//! files and the community wiki ("Research", "Technology modding", read 2026-12-09):
//!
//! - a technology needs `BASE_TECH_COST × research_cost` research points (O8: the saves write 165 for a researched
//!   technology of cost 1.5); a slot adds `1 + bonus` points a day (O8: +1 a day without a bonus, +1.05 at +5%),
//!   never less than `MIN_RESEARCH_SPEED`;
//! - before 1 January of the technology's `start_year` each year ahead adds `BASE_YEAR_AHEAD_PENALTY_FACTOR` (200%),
//!   recomputed every day, and the day's points are divided by `1 + penalty`, so the penalty shrinks while the
//!   research runs (the wiki's script; O8: the screen's days match the continuous form of it to the day);
//! - a slot without a technology saves up to `BASE_RESEARCH_POINTS_SAVED` days, used as research days once a
//!   technology is chosen;
//! - a technology needs at least one of the technologies whose `path` leads to it (if any does), every one of its
//!   `dependencies`, and none of its `XOR` technologies.
//!
//! **Guesses** (`docs/CANON.md`): an idle slot saves one day a day; saved days count at the day's rate when a
//! technology is chosen; whether the game finishes on the day our count does or one day earlier; progress beyond completion is
//! lost; progress on a technology taken out of its slot is kept for later. **Knowingly simplified** until the script
//! layer exists: no research bonus (ideas, technologies, difficulty, laws, design teams, licences, sharing), technologies
//! with an `allow` trigger or marked `is_special_project_tech` cannot be chosen, nor those only in folders the installed
//! DLC hide (a folder's `available` trigger, `has_dlc` only), nothing happens when a technology
//! completes besides becoming known (its unlocks and modifiers are not applied to the world yet).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use common::Fixed;
use data::{Database, Tag};

use crate::hash::{StateHash, StateHasher};
use crate::movement::MissingDefine;
use crate::time::{GameTime, HOURS_PER_YEAR};
use crate::world::World;
use crate::{Pulse, Rules, System};

/// What the research system needs of one technology.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechInfo {
    /// `research_cost`.
    pub cost: Fixed,
    pub start_year: Option<i64>,
    /// Technologies whose `path` leads here: one of them is needed.
    pub parents: Vec<String>,
    /// `dependencies`: all are needed.
    pub dependencies: Vec<String>,
    /// `XOR`: none may be known.
    pub excludes: Vec<String>,
    /// Whether a slot may take it (see the module documentation).
    pub selectable: bool,
}

/// The research constants and the technologies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResearchRules {
    /// `BASE_TECH_COST`: days of a technology of `research_cost = 1`.
    pub base_days: Fixed,
    /// `BASE_YEAR_AHEAD_PENALTY_FACTOR`.
    pub year_ahead_penalty: Fixed,
    /// `BASE_RESEARCH_POINTS_SAVED`.
    pub saved_days_max: Fixed,
    /// `MIN_RESEARCH_SPEED`.
    pub min_speed: Fixed,
    pub techs: BTreeMap<String, TechInfo>,
}

impl ResearchRules {
    pub fn from_database(db: &Database) -> Result<ResearchRules, MissingDefine> {
        let number = |path: &str| db.defines.number(path).ok_or_else(|| MissingDefine(path.to_string()));
        let mut techs: BTreeMap<String, TechInfo> = BTreeMap::new();
        let has_dlc = |name: &str| db.dlc.iter().any(|d| d == name);
        for def in &db.technologies.list {
            // A folder the installed DLC hide (`available`, e.g. `naval_folder` without Man the Guns) does not count;
            // one whose trigger cannot be evaluated does not either.
            let in_research_folder = def.folders.iter().any(|p| {
                db.technologies
                    .folder(&p.folder)
                    .is_some_and(|f| !f.doctrine && f.is_available(&has_dlc).unwrap_or(false))
            });
            let selectable = def.research_cost.is_some()
                && in_research_folder
                && !def.has_script("allow")
                && def.flag("is_special_project_tech") != Some(true);
            techs.insert(
                def.name.clone(),
                TechInfo {
                    cost: def.research_cost.unwrap_or(Fixed::ZERO),
                    start_year: def.start_year,
                    parents: Vec::new(),
                    dependencies: def.dependencies.iter().map(|(t, _)| t.clone()).collect(),
                    excludes: def.xor.clone(),
                    selectable,
                },
            );
        }
        for def in &db.technologies.list {
            for path in &def.paths {
                if let Some(child) = techs.get_mut(&path.leads_to)
                    && !child.parents.contains(&def.name)
                {
                    child.parents.push(def.name.clone());
                }
            }
        }
        Ok(ResearchRules {
            base_days: number("NDefines.NTechnology.BASE_TECH_COST")?,
            year_ahead_penalty: number("NDefines.NTechnology.BASE_YEAR_AHEAD_PENALTY_FACTOR")?,
            saved_days_max: number("NDefines.NTechnology.BASE_RESEARCH_POINTS_SAVED")?,
            min_speed: number("NDefines.NTechnology.MIN_RESEARCH_SPEED")?,
            techs,
        })
    }

    /// Research points a technology needs: `BASE_TECH_COST × research_cost`, its days at normal speed (the game's
    /// saves write these points: 165 for a researched technology of cost 1.5, oracle O8).
    pub fn points_needed(&self, tech: &TechInfo) -> Fixed {
        self.base_days * tech.cost
    }

    /// Research points a slot adds to `tech` in one day at `now` with the research `bonus` (+0.15 for +15%): the
    /// speed divided by the ahead-of-time penalty of that day. (The saves show +1 a day without a bonus, +1.05 with
    /// +5%, oracle O8.)
    pub fn daily_points(&self, tech: &TechInfo, bonus: Fixed, now: GameTime) -> Fixed {
        let speed = (Fixed::ONE + bonus).max(self.min_speed);
        let ahead = tech
            .start_year
            .map(|year| GameTime(year.saturating_mul(HOURS_PER_YEAR)).0.saturating_sub(now.0).max(0))
            .and_then(|hours| Fixed::from_int(hours).checked_div(Fixed::from_int(HOURS_PER_YEAR)))
            .unwrap_or(Fixed::ZERO);
        let penalty = self.year_ahead_penalty * ahead;
        speed.checked_div(Fixed::ONE + penalty).unwrap_or(Fixed::ZERO)
    }
}

/// One research slot.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Slot {
    pub tech: Option<String>,
    /// Days saved while idle.
    pub saved: Fixed,
}

/// A country's research.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CountryResearch {
    pub known: BTreeSet<String>,
    pub slots: Vec<Slot>,
    /// Research points of technologies started and not finished, in a slot or not
    /// ([`ResearchRules::points_needed`] finishes one).
    pub progress: BTreeMap<String, Fixed>,
}

/// Why a technology cannot be put in a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blocked {
    UnknownTechnology,
    /// It has an `allow` trigger, is a special project's or is not in a research folder the installed DLC show (see the
    /// module docs).
    NotSelectable,
    AlreadyKnown,
    /// Another slot of the country researches it.
    InAnotherSlot,
    /// None of the technologies leading to it is known.
    NoParent,
    MissingDependency(String),
    Excluded(String),
}

impl fmt::Display for Blocked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Blocked::UnknownTechnology => write!(f, "no such technology"),
            Blocked::NotSelectable => write!(f, "it cannot be chosen yet"),
            Blocked::AlreadyKnown => write!(f, "already researched"),
            Blocked::InAnotherSlot => write!(f, "researched in another slot"),
            Blocked::NoParent => write!(f, "none of the technologies leading to it is known"),
            Blocked::MissingDependency(t) => write!(f, "needs {t}"),
            Blocked::Excluded(t) => write!(f, "excluded by {t}"),
        }
    }
}

impl CountryResearch {
    /// Whether `tech` may be put in a slot now.
    pub fn can_start(&self, rules: &ResearchRules, tech: &str) -> Result<(), Blocked> {
        let info = rules.techs.get(tech).ok_or(Blocked::UnknownTechnology)?;
        if !info.selectable {
            return Err(Blocked::NotSelectable);
        }
        if self.known.contains(tech) {
            return Err(Blocked::AlreadyKnown);
        }
        if self.slots.iter().any(|s| s.tech.as_deref() == Some(tech)) {
            return Err(Blocked::InAnotherSlot);
        }
        if !info.parents.is_empty() && !info.parents.iter().any(|p| self.known.contains(p)) {
            return Err(Blocked::NoParent);
        }
        if let Some(d) = info.dependencies.iter().find(|d| !self.known.contains(*d)) {
            return Err(Blocked::MissingDependency(d.clone()));
        }
        if let Some(x) = info.excludes.iter().find(|x| self.known.contains(*x)) {
            return Err(Blocked::Excluded(x.clone()));
        }
        Ok(())
    }

    /// Puts `tech` in `slot` (checked by the caller with [`CountryResearch::can_start`]), spending the slot's saved
    /// days; `None` empties the slot and keeps the progress made.
    pub fn assign(&mut self, rules: &ResearchRules, slot: usize, tech: Option<&str>, now: GameTime) {
        let Some(s) = self.slots.get_mut(slot) else { return };
        s.tech = tech.map(str::to_string);
        let Some(name) = tech else { return };
        let Some(info) = rules.techs.get(name) else { return };
        let saved = std::mem::replace(&mut s.saved, Fixed::ZERO);
        let gained = saved * rules.daily_points(info, Fixed::ZERO, now);
        *self.progress.entry(name.to_string()).or_insert(Fixed::ZERO) += gained;
        self.finish(rules, slot);
    }

    /// Completes the technology of `slot` if its points reached what it needs.
    fn finish(&mut self, rules: &ResearchRules, slot: usize) {
        let Some(s) = self.slots.get_mut(slot) else { return };
        let Some(name) = s.tech.clone() else { return };
        let needed = rules.techs.get(&name).map_or(Fixed::ZERO, |info| rules.points_needed(info));
        if self.progress.get(&name).is_some_and(|p| *p >= needed) {
            self.progress.remove(&name);
            self.known.insert(name);
            s.tech = None;
        }
    }

    /// One day of research.
    pub fn day(&mut self, rules: &ResearchRules, now: GameTime) {
        for i in 0..self.slots.len() {
            let Some(s) = self.slots.get_mut(i) else { continue };
            match s.tech.as_ref().and_then(|t| rules.techs.get(t).map(|info| (t.clone(), info))) {
                Some((name, info)) => {
                    let gained = rules.daily_points(info, Fixed::ZERO, now);
                    *self.progress.entry(name).or_insert(Fixed::ZERO) += gained;
                    self.finish(rules, i);
                }
                None => {
                    s.tech = None;
                    s.saved = (s.saved + Fixed::ONE).min(rules.saved_days_max);
                }
            }
        }
    }
}

/// Every country's research at the start: the technologies its history sets (with the DLC `if` blocks run; a later
/// entry for a technology wins, level 0 removes it) and its `set_research_slots`, else `base_slots`
/// (`NCountry.BASE_RESEARCH_SLOTS`). Only the undated history counts (the 1936 start); the data layer keeps the last
/// top-level `set_research_slots`.
pub fn start_research(db: &Database, base_slots: i64, countries: &[Tag]) -> BTreeMap<Tag, CountryResearch> {
    let has_dlc = |name: &str| db.dlc.iter().any(|d| d == name);
    let mut out = BTreeMap::new();
    for &country in countries {
        let history = db.country_history.get(country);
        let technologies = history
            .map(|h| h.start(&has_dlc).map(|s| s.technologies).unwrap_or_else(|_| h.technologies.clone()))
            .unwrap_or_default();
        let mut levels: BTreeMap<String, Fixed> = BTreeMap::new();
        for (tech, level) in technologies {
            levels.insert(tech, level);
        }
        let known = levels.into_iter().filter(|(_, level)| *level > Fixed::ZERO).map(|(t, _)| t).collect();
        let slots = history.and_then(|h| h.research_slots).unwrap_or(base_slots).max(0);
        let slots = (0..slots).map(|_| Slot::default()).collect();
        out.insert(country, CountryResearch { known, slots, progress: BTreeMap::new() });
    }
    out
}

/// One day of research for every country, in tag order. Daily.
#[derive(Debug, Default)]
pub struct Researching;

impl System for Researching {
    fn name(&self) -> &str {
        "research"
    }

    fn pulse(&self) -> Pulse {
        Pulse::Daily
    }

    fn run(&self, world: &mut World, rules: &Rules) {
        let Some(research) = rules.research.as_ref() else { return };
        let now = world.time;
        for country in world.research.values_mut() {
            country.day(research, now);
        }
    }
}

impl StateHash for Slot {
    fn hash_into(&self, h: &mut StateHasher) {
        self.tech.hash_into(h);
        self.saved.hash_into(h);
    }
}

impl StateHash for CountryResearch {
    fn hash_into(&self, h: &mut StateHasher) {
        self.known.hash_into(h);
        self.slots.hash_into(h);
        self.progress.hash_into(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(s: &str) -> Fixed {
        Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
    }

    fn tech(cost: &str, start_year: Option<i64>, parents: &[&str]) -> TechInfo {
        TechInfo {
            cost: f(cost),
            start_year,
            parents: parents.iter().map(|p| p.to_string()).collect(),
            dependencies: Vec::new(),
            excludes: Vec::new(),
            selectable: true,
        }
    }

    fn rules() -> ResearchRules {
        let mut techs = BTreeMap::new();
        techs.insert("a".to_string(), tech("1", Some(1936), &[]));
        techs.insert("b".to_string(), tech("1.5", Some(1936), &["a"]));
        techs.insert("c".to_string(), tech("1", Some(1937), &["a", "x"]));
        techs.insert("d".to_string(), TechInfo { excludes: vec!["c".into()], ..tech("1", None, &[]) });
        techs.insert("e".to_string(), TechInfo { dependencies: vec!["b".into()], ..tech("1", None, &[]) });
        techs.insert("hidden".to_string(), TechInfo { selectable: false, ..tech("1", None, &[]) });
        ResearchRules {
            base_days: f("110"),
            year_ahead_penalty: f("2"),
            saved_days_max: f("30"),
            min_speed: f("0.1"),
            techs,
        }
    }

    fn jan_1(year: i64) -> GameTime {
        GameTime(year * HOURS_PER_YEAR)
    }

    #[test]
    fn days_follow_cost_bonus_and_the_year_ahead() {
        let r = rules();
        let now = jan_1(1936);
        // Points needed: 110 for a cost of 1, 165 for 1.5; one point a day at normal speed, 1.15 at +15%.
        assert_eq!((r.points_needed(&r.techs["a"]), r.points_needed(&r.techs["b"])), (f("110"), f("165")));
        assert_eq!(r.daily_points(&r.techs["a"], Fixed::ZERO, now), Fixed::ONE);
        assert_eq!(r.daily_points(&r.techs["a"], f("0.15"), now), f("1.15"));
        // One year early: +200%, a third of a point.
        assert_eq!(r.daily_points(&r.techs["c"], Fixed::ZERO, now), Fixed::ONE.checked_div(f("3")).unwrap());
        // Half a year early: +100%.
        let half = GameTime(now.0 + HOURS_PER_YEAR / 2);
        assert_eq!(r.daily_points(&r.techs["c"], Fixed::ZERO, half), f("0.5"));
        // The speed floor.
        assert_eq!(r.daily_points(&r.techs["a"], f("-5"), now), f("0.1"));
    }

    #[test]
    fn prerequisites_dependencies_and_exclusions() {
        let r = rules();
        let mut c = CountryResearch { slots: vec![Slot::default(), Slot::default()], ..Default::default() };
        assert_eq!(c.can_start(&r, "a"), Ok(()));
        assert_eq!(c.can_start(&r, "b"), Err(Blocked::NoParent));
        assert_eq!(c.can_start(&r, "zzz"), Err(Blocked::UnknownTechnology));
        assert_eq!(c.can_start(&r, "hidden"), Err(Blocked::NotSelectable));
        c.known.insert("a".into());
        assert_eq!(c.can_start(&r, "a"), Err(Blocked::AlreadyKnown));
        // One parent of two is enough.
        assert_eq!(c.can_start(&r, "c"), Ok(()));
        assert_eq!(c.can_start(&r, "e"), Err(Blocked::MissingDependency("b".into())));
        c.assign(&r, 0, Some("c"), jan_1(1936));
        assert_eq!(c.can_start(&r, "c"), Err(Blocked::InAnotherSlot));
        c.known.insert("c".into());
        assert_eq!(c.can_start(&r, "d"), Err(Blocked::Excluded("c".into())));
    }

    #[test]
    fn a_technology_completes_after_its_days() {
        let r = rules();
        let mut c = CountryResearch { slots: vec![Slot::default()], ..Default::default() };
        let start = jan_1(1936);
        c.assign(&r, 0, Some("a"), start);
        for day in 1..=109 {
            c.day(&r, GameTime(start.0 + day * 24));
            assert!(!c.known.contains("a"), "done early, day {day}");
        }
        assert_eq!(c.progress["a"], f("109"));
        c.day(&r, GameTime(start.0 + 110 * 24));
        assert!(c.known.contains("a"), "110 points after 110 days");
        assert_eq!(c.slots[0].tech, None);
        assert!(c.progress.is_empty());
    }

    #[test]
    fn idle_slots_save_days_up_to_the_cap() {
        let r = rules();
        let mut c = CountryResearch { slots: vec![Slot::default()], ..Default::default() };
        let start = jan_1(1936);
        for day in 1..=40 {
            c.day(&r, GameTime(start.0 + day * 24));
        }
        assert_eq!(c.slots[0].saved, f("30"));
        c.assign(&r, 0, Some("a"), start);
        assert_eq!(c.slots[0].saved, Fixed::ZERO);
        assert_eq!(c.progress["a"], f("30"), "30 saved days are 30 points at normal speed");
    }

    #[test]
    fn progress_is_kept_when_a_slot_changes() {
        let r = rules();
        let mut c = CountryResearch { slots: vec![Slot::default()], ..Default::default() };
        let start = jan_1(1936);
        c.assign(&r, 0, Some("a"), start);
        for day in 1..=10 {
            c.day(&r, GameTime(start.0 + day * 24));
        }
        c.assign(&r, 0, None, start);
        let kept = c.progress["a"];
        assert_eq!(kept, f("10"));
        c.day(&r, GameTime(start.0 + 11 * 24));
        assert_eq!(c.progress["a"], kept);
        assert_eq!(c.slots[0].saved, Fixed::ONE);
    }

    /// Days until done when a technology is put in a slot at `now`, counting the daily research at each midnight.
    fn days_to_finish(r: &ResearchRules, tech: &str, now: GameTime) -> i64 {
        let mut c = CountryResearch { slots: vec![Slot::default()], ..Default::default() };
        c.assign(r, 0, Some(tech), now);
        let mut midnight = GameTime((now.0 / 24 + 1) * 24);
        for day in 1..=5000 {
            c.day(r, midnight);
            if c.known.contains(tech) {
                return day;
            }
            midnight = midnight.plus_hours(24);
        }
        panic!("{tech} never finished");
    }

    /// Oracle O8: the research screen of Poland (no research bonus) on 10 January 1936 at 15:00 showed 537 days
    /// for `infantry_weapons2` (cost 1.5, 1938), 888 for `improved_infantry_weapons` (2, 1939), 1143 for
    /// `improved_infantry_weapons_2` (2, 1940) and 971 for `support_weapons3` (1.5, 1940); and 535 days for the first
    /// on 13 January at 20:00. The wiki's shrinking penalty gives 537.3, 888.1, 1143.7, 971.7 and 535.4 days.
    #[test]
    fn oracle_o8_research_days_ahead_of_time() {
        let mut r = rules();
        r.techs.insert("iw2".into(), tech("1.5", Some(1938), &[]));
        r.techs.insert("iiw".into(), tech("2", Some(1939), &[]));
        r.techs.insert("iiw2".into(), tech("2", Some(1940), &[]));
        r.techs.insert("sw3".into(), tech("1.5", Some(1940), &[]));
        let jan_10 = GameTime(jan_1(1936).0 + 9 * 24 + 15);
        let jan_13 = GameTime(jan_1(1936).0 + 12 * 24 + 20);
        for (name, at, shown) in [
            ("iw2", jan_10, 537),
            ("iiw", jan_10, 888),
            ("iiw2", jan_10, 1143),
            ("sw3", jan_10, 971),
            ("iw2", jan_13, 535),
        ] {
            let days = days_to_finish(&r, name, at);
            // One more than the screen, which seems to show the whole part of the continuous 537.3; whether the
            // game finishes on that day or the next is not measured yet.
            assert_eq!(days, shown + 1, "{name}: {days} days, the game showed {shown}");
        }
    }
}
