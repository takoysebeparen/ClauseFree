# Canon ledger

ClauseFree aims to be *indistinguishable to the eye* from the original, not bit-identical. This file is the ledger of
where our behaviour comes from and where it knowingly differs.

## Sources of truth, in priority order

1. **Game data files** (`common/`, `history/`, `map/`, `interface/`, `localisation/`, ...).
2. **Documentation shipped with the game** (`documentation/*.md`).
3. **Oracle observation**: measured behaviour of the real game in a controlled scenario (see ARCHITECTURE.md, section 8).
4. **The community wiki** (<https://hoi4.paradoxwikis.com>). Useful, but sometimes outdated or imprecise: a claim from
   the wiki is a hypothesis until an oracle measurement confirms it.
5. **Guesses.** Not allowed without an entry below that marks them as such.

Disassembling or decompiling the game executable is **not** a permitted source. See CONTRIBUTING.md.

## Reference game build

Entries below were checked against the installation's `hoi4_rev.txt`. Current reference: **game 1.20.1.0, revision
`0fd124c5`** (built 2026-11-25, with DLC up to `dlc054_to_the_bitter_end`). Earlier entries were first made on
revisions `7c6c1c59` and `8873ec77` (1.20.0.0). Re-check on `0fd124c5` (2026-12-01): `parse_all --baseline` reads
6334 script files with the same 39 known problem files and no new ones; the `coverage` example reports no unknown keys
(only deferred script blocks and defects of the game's own files, 99 in all); the whole test suite passes with
`HOI4_DIR` set, including the golden state hashes of the start world, which are built from the data. Oracle results
measured on `8873ec77` (O1-O3, O2b-O2j) were **not** re-measured; they are assumed to carry over because the combat
defines tests and the hashes did not change, which is evidence, not proof. When the game updates, re-run
`parse_all --baseline` and the `coverage` example, then update this section.

## Entry template

```
### <system / mechanic>
- Status: verified | wiki-only | guess | knowingly-simplified
- Source: <file path / doc / scenario id / wiki page>
- Behaviour: <what the original does>
- Ours: <what we do, and why it differs if it does>
- Test: <test name or scenario id>
```

## Known problems in the frozen prototype (`legacy/`, tag `skeleton-v0`)

The prototype was built feature-by-feature from prompts and was not verified against the game. Treat **everything**
in it as unverified. The items below are known to be wrong or invented and must be re-derived from the sources above
when the corresponding system is rebuilt:

- Battalion/division statistics use invented scales (for example strength 100 per battalion, where the data files say
  25) and invented attack/defence numbers; real values come from equipment, not from `common/units`.
- Supply uses a fixed "radius 3 from a hub" model; the real system is not this.
- Combat tactics, combat phases, tactic probabilities, counter-pick bonuses and phase durations are hardcoded numbers;
  the original defines tactics in `common/combat_tactics/` and the exact resolution is unmeasured.
- Production, trade, resource consumption and efficiency formulas are simplified inventions.
- Experience, commander skill effects and the "air superiority" model are invented.
- Country and region identifiers (`"GER"`, `"FRA"`, state ids 17 and 51, a fixed player country) are hardcoded in
  several places.
- The UI windows are invented, not derived from `interface/*.gui`.
- User-visible text and comments are in Russian, and content names are hardcoded in English/German/French.

What is reusable (after review and translation): file loaders (tokenizer, states, provinces, rivers, heightmap,
flags, `.dds` decoding, BMFont, localisation), map rendering, camera.

## Verified entries

### Script syntax and malformed original files
- Status: verified (by parsing a full installation)
- Source: all `.txt/.gfx/.gui/.asset/.mod/.map` files of game revisions `7c6c1c59` and `8873ec77` (base game, `integrated_dlc/`, `dlc/`).
- Behaviour: the original ships files with defects and still runs, so it evidently tolerates them: an unclosed `{` at end of file (60 occurrences), a stray `}`,
  stray quotes, a key with no value. 39 files are affected; they are listed in
  `crates/clausewitz/baseline/hoi4-8873ec77.txt`. `interface/credits.txt` is plain text, not script.
- Ours: the parser reports each defect as a diagnostic and recovers (the tree keeps everything parsed so far), so
  engine behaviour for these files matches "tolerate". **Unmeasured:** how the original recovers (for example whether a
  quoted string may span lines). To be checked with an oracle scenario before relying on it.
- Test: `crates/clausewitz/tests/parser.rs`, `cargo run --release -p clausewitz --example parse_all -- --baseline ...`

### Layering of base game, DLC and mods
- Status: wiki-only
- Source: community wiki, "Modding", section "Loading files" (https://hoi4.paradoxwikis.com/Modding).
- Behaviour (wiki): load order is base game, then DLC "in the order of their internal ID (follows release date)", then
  the user directory, then mods ordered by the file names of their descriptors (overridable with `dependencies`). A
  same-named file in a later source replaces the earlier one; `replace_path` unloads everything previously loaded from
  a folder.
- Ours: base, then `integrated_dlc/*`, then `dlc/*`, each sorted by folder name (`dlcNNN_...`, i.e. internal id);
  mods on top in the order given by the caller. **Not yet implemented:** the user-directory layer and ordering mods by
  descriptor file name / `dependencies`. **Unverified:** where `integrated_dlc` sits (the wiki does not mention it).
- Test: `crates/vfs/tests/layers.rs`

### DLC present
- Status: guess
- Source: each DLC folder (`dlc/*`, `integrated_dlc/*`) holds a `.dlc` descriptor with `name = "..."` (for example
  `dlc034.dlc`: `name = "No Step Back"`), the name the trigger `has_dlc` uses ("Checks if player has a DLC",
  `documentation/triggers_documentation.md`). The launcher's `dlc_load.json` in the user directory lists
  `disabled_dlcs`.
- Ours: `vfs::Layer::dlc` is read from the first `*.dlc` file of a DLC folder; `Vfs::dlc_names` lists them and
  `data::Database::dlc` keeps them. **Guess:** `has_dlc` is true for every DLC whose folder is a layer, the
  integrated ones included; `disabled_dlcs` is not read yet (empty on the maintainer's machine, 2026-12-07). Folders
  without a descriptor name (wallpapers, artbook, soundtrack) count as no DLC. "Man the Guns" exists in both
  `integrated_dlc` and `dlc`.
- Test: `crates/vfs/tests/layers.rs` (`dlc_layers_take_their_name_from_the_descriptor`)

### Evaluation order of files and duplicate definitions
- Status: wiki-only
- Source: https://hoi4.paradoxwikis.com/Modding, section "Loading files".
- Behaviour (wiki): for most folders files are evaluated in ASCII order of their file names (upper case before lower
  case). How duplicate definitions are resolved depends on the kind of object ("some prefer the first-created entry,
  some prefer the last-created entry"). For states, the wiki's example shows the **first** evaluated definition kept.
  The order of tags in `common/country_tags` matters.
- Ours: `data::source::evaluation_order` sorts by file name bytes. States: first definition kept (wiki). Terrain
  categories, country tags, province ids/colours: first kept, **guess**, reported as `Redefinition`.
- Test: `crates/data/tests/loaders.rs` (`first_state_definition_wins_in_evaluation_order`)

### Quoted strings end at a newline
- Status: wiki-only
- Source: https://hoi4.paradoxwikis.com/Modding, section "Code structure": "A space will not interrupt the string, but a direct newline will." The
  same section says strings are limited to 255 characters (not enforced by us yet).
- Ours: the lexer ends an unterminated string at the end of the line. On the real installation this turned all stray
  quotes in the original files into local problems (39 malformed files remain: 60 unclosed braces, 3 stray `}` and one key without a value).
- Test: `crates/clausewitz/tests/parser.rs` (`unterminated_string_and_math`)

### Number representation
- Status: wiki-only, contradictory
- Source: community wiki, "Data structures" (variables): a signed 32-bit whole part plus a fraction from 0 to 99 999;
  elsewhere: modifiers support at most 3 decimals.
- Ours: `common::Fixed`, i64 scaled by 100 000 (5 decimals); parsing drops digits beyond the fifth (toward zero) and
  rejects whole parts beyond the 32-bit range. **To measure:** precision, rounding, overflow behaviour (oracle).
- Test: `crates/common/src/fixed.rs`

### Duplicate keys inside one block
- Status: guess
- Source: real data, e.g. some states define `state_category` twice and one defines `resources` twice.
- Ours: the first is used and the rest are reported as `Duplicate`. Which one the original uses is unmeasured.

### Country colours
- Status: guess (to be checked against screenshots of the original, `docs/M6_MAP.md` step 3)
- Source: a colour exists both in the country file (`color`) and in `common/countries/colors.txt` (`color`,
  `color_ui`).
- Ours: all three are stored. The political map (`render::colors::political_color`) uses `color` from `colors.txt`,
  else the country file's `color`. `hsv { h s v }` is converted with the standard HSV model (components 0..1,
  hue in sixths of a turn); the game's own conversion is not documented. At the 1936 start every state owner has a
  colour (checked by `crates/render/tests/political.rs`).

### Sub-unit stats are modifiers on top of equipment
- Status: wiki-only
- Source: community wiki, "Unit modding" (https://hoi4.paradoxwikis.com/Unit_modding), section "Modifiers": e.g.
  `soft_attack = -0.1` on a unit means "10% less Soft Attack than they would usually get from its equipment";
  `maximum_speed` acts as a bonus multiplier: `<base speed> * (1 + maximum_speed)`. Other keys (`max_organisation`,
  `combat_width`, `max_strength`, `manpower`, `training_time`) are absolute values of the unit.
- Ours: `data::units` stores every number as written; the combat and division systems decide which rule applies and
  must verify it against the original (oracle).

### Equipment syntax, archetypes and duplicate archetypes
- Status: verified (official syntax reference shipped with the game)
- Source: `common/units/equipment/_documentation.md`; header of `common/units/equipment/x_plane_airframes.txt`
  ("This file must be evaluated after the file(s) defining the archetypes being duplicated. The equipment
  attributes alias, type, variant_name, and derived_variant_name are not duplicated.").
- Ours: `data::equipment` loads `equipments` and `duplicate_archetypes`; entries of the latter count as archetypes.
  Inheritance is described in "Equipment inheritance"; modular equipment in "Equipment modules".
- Original defects found: `max_strength = 250§` in `ship_hull_carrier.txt`; several duplicated stat keys in equipment
  and sub-units (first one kept, reported).

### Terrain-like combat situations
- Status: guess (list observed in files)
- Source: sub-unit blocks `river`, `amphibious`, `fort` and `snow` take the same shape as terrain blocks but are not
  categories in `common/terrain`.
- Ours: `data::units::COMBAT_SITUATIONS`; any other block name must be a terrain category or it is reported.

### Balance constants live in Lua
- Status: verified (files load completely)
- Source: `common/defines/00_defines.lua`, `00_graphics.lua`, `01_career_profile.lua` (revision `7c6c1c59`; re-checked on `8873ec77`, where
  patch 1.20 changed `00_defines.lua` and `NDefines` has 5927 values).
- Behaviour: three global tables (`NDefines`, `NDefines_Graphics`, `NDefines_CareerProfile`); the last two are copied
  into `NDefines` by a `for k,v in pairs(...) do NDefines[k] = v end` loop at the end of their files. Five constants
  are written as products (`7 * 24`). Mods override single values with `NDefines.<section>.<key> = <value>`.
- Ours: `data::lua` reads this subset (tables, numbers, strings, booleans, `nil`, `+ - * /` with parentheses, the merge
  loop); anything else is reported as unsupported, never guessed. Files run in evaluation order, so later
  assignments win. The whole installation loads with no problems.
- **To measure:** Lua computes in floating point and the engine then stores the result; we compute in `Fixed`
  directly. For the products in the base game this is exact; a division that does not terminate (`1 / 3`) may differ
  in the last digit.
- Test: `crates/data/tests/defines.rs`

### Equipment inheritance
- Status: wiki-only, partly guessed
- Source: community wiki, "Equipment modding": "Archetype equipment is used to assign more general attributes that
  regular equipment then inherits via the archetype attribute"; `parent` is "the previous version of equipment".
- Ours: `Equipment::effective` follows the `archetype` chain; own values win; `parent` is not followed for stats.
  **Guesses:** `is_archetype` and `is_buildable` are never inherited (base-game archetypes are all unbuildable while
  their variants are buildable); list attributes (`type`, `upgrades`, `resources`) are replaced as a whole, not
  merged. All 342 equipment entries of the real installation resolve. The deferred script blocks
  (`can_be_produced`, `can_be_lend_leased`, ...) are recorded by name (`EquipmentDef::scripts`) and inherited from
  the archetype chain like the other keys (**guess**), so production knows a `can_be_produced` trigger exists.
- Copies made by duplicate archetypes: a duplicate archetype (`light_tank_aa_chassis`, archetype
  `light_tank_chassis`) also copies every equipment of its archetype. The copy of `light_tank_chassis_1` is named
  `light_tank_aa_chassis_1`: the comment in `x_tank_chassis.txt` says "For each duplicated equipment type (excluding
  the archetype)" and gives that name as its example. These names are defined nowhere in the files, yet
  technologies enable 99 of them and AI files and `variant_name` lists use them. `Equipment::duplicate_source`
  resolves such a name (duplicate name + what follows the archetype name in the source's name; the source must have
  that archetype and not be an archetype); the copies themselves, with `for_each` changes, are not built yet.
  **Status of the naming rule:** read from one example and confirmed by every reference in the base game.
- Test: `crates/data/tests/oob.rs` (`equipment_inherits_from_its_archetype`), `crates/data/tests/technologies.rs`
  (`duplicate_archetypes_imply_copies_of_their_variants`)

### Equipment modules
- Status: verified (files load completely); module stat arithmetic unmeasured
- Source: `common/units/equipment/modules/*.txt` (revision `8873ec77`, a key inventory of the files) for the module
  blocks, which the shipped documentation does not cover; `common/units/equipment/_documentation.md` for
  `module_slots`, `module_count_limit` and `default_modules` on equipment.
- Ours: `data::modules` stores every module as written: `category`, `add_stats` / `multiply_stats` /
  `add_average_stats`, per-mission stats, costs, conversions, restrictions and the slots a module opens
  (`allowed_module_categories`). An `equipment_modules` block with a `limit` (a `has_dlc` trigger) marks its modules
  as conditional; the trigger is deferred to the script VM. Module categories are not declared anywhere: a category
  exists when a module names it. Stat names are not checked (no file lists them; modules use names such as `thrust`
  that no equipment sets). 312 modules in 95 categories load with no unknown keys; every module, category and resource
  named by modules and equipment exists.
- Slot inheritance: `module_slots = inherit`, `<slot> = inherit` and `<default module> = inherit` (the last is
  undocumented, used by `ship_hull_midget_submarine`) take "the parent equipment type" (documentation): the `parent`
  equipment if set, else the archetype. **Verified by data consistency:** with the archetype, `heavy_cruiser_3` and
  `heavy_cruiser_4` would put default modules into `front_1_custom_slot` / `rear_2_custom_slot`, which only
  `heavy_cruiser_1` (reached through `parent`) defines. Inherited count limits follow the documentation (overridden by
  a limit with the same match conditions; "same" is taken as the same set, in any order — a guess).
- **To measure:** how `add_stats`, `multiply_stats` and `add_average_stats` combine with the frame's stats and with
  `module_add_stats_multiplier`; what `need_equipment_modules = { any = { ... } }` in sub-units means (still deferred).
- Original defects found: `ship_hull_escort_carrier` sets a default module for `mid_2_custom_slot`, a slot it does
  not have; `module_slots = inherit` written twice in three light cruisers; duplicated `xp_cost` and
  `dismantle_cost_ic` in two tank modules (first kept); six empty `can_convert_from = { }` blocks (ignored).
- Test: `crates/data/tests/modules.rs`

### Equipment upgrades
- Status: files load completely; how levels combine with modules measured by O6 (see "Equipment designs")
- Source: `common/units/equipment/upgrades/*.txt` (land, air, naval; 37 upgrades); wiki ("Tank designer", read
  2026-12-07) for the meaning: per level "Reliability: –1.5%", "Max Speed: +0.1 km/h".
- Ours: `data::upgrades` keeps `max_level`, the stat keys written in the upgrade (a share per level, such as
  `reliability = -0.015`) and `add_stats` (added per level). Costs, level requirements and resource thresholds are
  deferred (research and production do not use them yet).
- Test: `crates/sim/tests/design.rs`

### Equipment designs
- Status: **verified by oracle O6** (2026-12-09, installed game `0fd124c5`, all DLC; the game version was not noted)
  for German light tank designs; other archetypes (aircraft, ships) unmeasured
- Source: `documentation/effects_documentation.md`, `create_equipment_variant`: modules and upgrade levels not
  written are "inherit[ed] from the parent", `parent_version` "Default 0. If not found the default variant will be
  used", `empty` clears a slot, and without `allow_without_tech` the variant is created "once the type research
  completes"; `design_team = mio:my_mio_token # Optional`. Equipment `default_modules` and
  `module_add_stats_multiplier` (`common/units/equipment/*`); modules (`add_stats`, `multiply_stats`); upgrades;
  organizations (see "Military-industrial organizations").
- Oracle O6 (`oracle/README.md`): tank designer stats and tooltips of "Panzer I Ausf. A" and "Panzer II", division
  designer of "Panzer-Division". The speed tooltip of Panzer I lists chassis +5.0, gasoline engine +1.3, Christie
  suspension +1.1, armour −0.1, engine +0.5 = 7.9: the Christie share (+20%) is taken of 5.9 = 5 + 0.5 + 0.5 − 0.1, not
  of the chassis' 5. The reliability tooltip lists chassis +95.0%, engine −7.1%, armour −1.4% (shares of 95%).
- Ours (`sim::design`): a design is the type's default variant (its `default_modules`, no upgrades) or an earlier
  design of the same type, with the variant's modules and upgrade levels on top. Its stats are, for every stat,
  `(type value + Σ module add_stats × (1 + module_add_stats_multiplier of the type) + Σ level × upgrade add_stats) ×
  (1 + Σ module multiply_stats + Σ level × upgrade share + organization bonus)`. The organization bonus is the
  design team's `initial_trait` `equipment_bonus` when its equipment types match the design; it is one more share
  (Panzer II, Daimler-Benz, −5% cost: 8.85 × (1 − 0.2 − 0.05) = 6.6375, shown 6.63; multiplying would give 6.72).
- Measured (O6) and matched exactly after cutting digits: Panzer I speed 7.9 (7.965), reliability 86.4% (86.45%),
  soft/hard attack 8/2, piercing 6, fuel use 2.25, cost 5.64 (5.6 in the production list); Panzer II speed 8.6
  (8.64), reliability 91.0%, soft attack 15.7 (15 × 1.05, the chassis' `module_add_stats_multiplier`), hard 5.2,
  piercing 20, hardness 80%, armour 26.1 (27.5 × 0.95), defence 2.3 (2 × (1 + 0.2 − 0.05)), fuel use 2.15, cost
  6.63; "Panzer II Ausf. A" 6.4 in the production list (6.4875). Numbers on screen are **cut, not rounded** (7.965
  shows 7.9; the wiki's chassis table 5.1 for 4 km/h is (4 + 0.5) × 1.15 = 5.175 cut).
- The tank designer shows the stats of the role's battalion, not of the equipment: its breakthrough 20.8 is the
  light tank battalion's (`light_armor` `breakthrough = 0.15`, 18.1125 × 1.15), and its HP 3.2 / 3.3 is the
  battalion's (see "Divisions at the start"). The division designer agrees: 4 × 18.1125 × 1.15 + the rest = 112.8.
- The prediction made before O6 (shares on the type value only, additions after; no organization bonus) was wrong:
  it gave 7.65 km/h and cost 6.58 for Panzer I. It came from misreading the wiki's chassis table as rounded.
- Guesses left: `module_add_stats_multiplier` scales module additions and not upgrade additions (no upgrade adds an
  attack); a country's designs of one type are versions 1, 2, ... in creation order; a variant without
  `design_team` keeps its parent's; organization traits other than the initial one are not counted; modules with
  `add_average_stats` are refused (no tank module uses them).
- Starting designs: `CountryHistory::start` runs `create_equipment_variant` with the other start effects (DLC `if`
  blocks included); a design is created when the starting technologies enable its type. A division's
  `force_equipment_variants = { <type> = { owner = X creator = Y version_name = "..." } }` carries the design of
  its `creator` (else `owner`, else its country): AFG_1936_nsb names France's "FT mod. 31" with `owner = AFG creator
  = FRA`. Without `version_name` it names an equipment type (`infantry_equipment_0 = { owner = "SOV" }`), used
  instead of the newest one (its default variant if it takes modules).
- Open: the division designer shows the Panzer-Division with Panzer II, while its order of battle gives the
  divisions Panzer I: which design a template shows (probably the newest) is a designer question, not a division
  one, and is not modelled.
- Not modelled: tank roles (tank destroyer, SP artillery: role modifiers by sub-unit),
  `module_multiply_stats_multiplier` (no base game file uses it), module count limits and slot rules (designs are
  taken as written), technology bonuses to designs.
- Test: `crates/sim/tests/design.rs` (`oracle_o6_tank_designs` checks every value above), `crates/sim/src/design.rs`

### Military-industrial organizations
- Status: partial (what designs need)
- Source: `common/military_industrial_organization/organizations/_documentation.md` (shipped with the game): an
  organization that `include`s another reuses every part ("there are no load order constriction when using
  include"); an `initial_trait` in the including one overrides only the parts it fills ("the rest will keep the
  original values"); `delete_included_values` empties parts; the initial trait "is unlocked from the start, and the
  bonuses applies directly"; `equipment_type` lists archetypes, categories or equipment groups.
- Ours: `data::mio` reads `include`, `equipment_type`, `delete_included_values` and the `initial_trait`'s
  `limit_to_equipment_type` and `equipment_bonus`, and resolves `include` chains. Trait trees, triggers, research
  bonuses and policies are deferred. Verified by O6 for `GER_daimler_benz_organization` (includes
  `generic_tank_organization`: −5% armour, defence and cost).
- Test: `crates/sim/tests/design.rs`

### Orders of battle (history/units)
- Status: verified (files load completely)
- Source: 609 files in `history/units` (revisions `7c6c1c59` and `8873ec77`).
- Ours: `data::oob` reads division templates (regiments, support, regimental support grid) and divisions (name or
  ordered name, location, template, start experience and equipment factors, forced variants). Fleets, air wings,
  officers and `instant_effect` (starting production, a script) are deferred. 804 templates and 5074 divisions load.
- Open: 22 files set `start_equipment_factor` at the top level; how it combines with a division's own factor is
  unknown. 32 divisions use templates that no OOB defines (`SWI_1939_BBA`, `AST_TFV_*`): those templates are created
  by script (decisions, focuses) before the OOB is loaded, so the reference is resolved by the script VM.
- Test: `crates/data/tests/oob.rs`

### Buildings
- Status: verified (files load completely); semantics of most keys unmeasured
- Source: `common/buildings/00_buildings.txt` and `01_landmark_buildings.txt` (revision `8873ec77`), including the
  comment at the top of the files: "if province_max is set, then building is provincial"; `country_modifiers` accept
  country modifiers and apply only to the controllers listed in `enable_for_controllers` "or if the list is empty";
  `local_resources_` may be followed by any resource name.
- Ours: `data::buildings` stores every value as written (costs, level caps, flags, modifiers, prerequisites, spawn
  points); what the values do is left to the economy, map and combat systems. `dlc_allowed` (a trigger) and
  `missing_tech_loc` (bindable localisation) are deferred. 56 buildings and 7 spawn points load with no unknown keys.
  Every building named by state history, terrain, prerequisites, `exclusive_with` and `spawn_point` exists, and every
  state history puts provincial buildings on provinces and the others on the state.
- Original defects found: `damage_factor` written twice (`0`, then `-1`) in the dams and canals, `only_costal` twice
  in `dockyard` (first kept, see "Duplicate keys inside one block"). Which `damage_factor` the original uses matters for
  strategic bombing and must be measured.
- Test: `crates/data/tests/buildings.rs`

### Technologies
- Status: verified (files load completely); research mechanics unmeasured
- Source: `common/technologies/*.txt` and `common/technology_tags/00_technology.txt` (revision `8873ec77`, a key
  inventory of the files). No shipped documentation covers technologies.
- Ours: `data::technologies` stores, as written: research cost, start year, research screen positions (`folder`),
  categories, `path` arrows (`leads_to_tech`, `research_cost_coeff`, `ignore_for_layout`), `XOR`, `dependencies`,
  sub-technologies, unlocks (`enable_equipments`, `enable_equipment_modules`, `enable_subunits`, `enable_building`),
  special project specialisations, `ai_research_weights`, experience-research keys and display switches. Every other
  `name = number` entry is kept as a country modifier, every other block as stats for a sub-unit or sub-unit category
  (stats, terrain / combat situation blocks, `battalion_mult`). Triggers, effects and AI weights (`allow`,
  `allow_branch`, `ai_will_do`, `on_research_complete`, `on_research_complete_limit`) and the `limit` of an unlock
  block are deferred to the script VM; an unlock with a `limit` is marked conditional. Categories and folders come
  from `technology_categories` / `technology_folders` (a folder's `available` trigger is deferred). 553
  technologies, 133 categories and 16 folders load with no unknown keys. Every category, folder, technology,
  equipment (counting duplicate-archetype copies, see "Equipment inheritance"), sub-unit, building, terrain and
  sub-unit category named by technologies exists, with one exception below.
- `XOR` is written in upper case in `industry.txt` and `MTG_naval.txt` (one empty block) and as `xor` in two
  special-forces technologies of `infantry.txt`; both are read. **Guess:** the original accepts both spellings;
  whether `xor` actually excludes `improved_special_forces` / `advanced_special_forces` in game is unverified.
- Doctrines are no longer technologies (since 1.17 they live in `common/doctrines`), though the doctrine folders
  are still declared in `technology_folders`. Technology sharing groups (`common/technology_sharing`) are not loaded
  yet.
- Each technology also records which of those script blocks it writes (`TechDef::scripts`), so the research system
  knows that an `allow` exists (see "Research").
- **To measure:** how `research_cost`, `start_year` (ahead-of-time penalty) and `research_cost_coeff` combine into
  research time (first version from defines and wiki: "Research"); what a `dependencies` value (`= 1`) means; what
  `XOR` does when both sides are researched by effect.
- Original defects found: `excavation1`-`excavation5` have `path = { research_cost_coeff = 1 }` without a target
  (reported); three empty `path = { }` blocks (ignored); `air_equipment` declared twice in `technology_categories`;
  `advanced_modern_tank_turret_tech` enables the module `advanced_modern_tank_turret`, which no file defines.
- Test: `crates/data/tests/technologies.rs`

### Ideas
- Status: verified (files load completely); effects of ideas unmeasured
- Source: `common/ideas/*.txt` and `common/idea_tags/00_idea.txt` (revision `8873ec77`, a key inventory of the files),
  including the comments in `00_idea.txt`: the ledger "can be define for idea > idea slot > idea category", "first one
  overrides the others"; `slot_ledgers` entries marked `invalid # must be overridden`.
- Ours: `data::ideas` reads `idea_categories` (slots, character slots with repeats, type, hidden, `politics_tab`,
  ledger, costs) and `slot_ledgers`, then every idea under its group key (an idea category or a slot) with the
  group's `law`, `designer` and `use_list_view` switches. An idea keeps, as written: name key, picture, ledger, costs,
  `level`, `default`, `cancel_if_invalid`, traits, `modifier` (country modifiers, `custom_modifier_tooltip`,
  `hidden_modifier`), `targeted_modifier` (target and modifiers), `research_bonus`, `equipment_bonus` (stats and
  `instant`) and `rule`. Triggers, effects and AI weights (`allowed`, `allowed_civil_war`, `allowed_to_remove`,
  `available`, `visible`, `cancel`, `do_effect`, `on_add`, `on_remove`, `ai_will_do`) are deferred; which of them an
  idea has is recorded. 6692 ideas and 14 categories load with no unknown keys. Every group is a category, slot or
  character slot; every research bonus names a technology category; every equipment bonus names an equipment, an
  equipment type, an equipment `alias` (`destroyer`) or an equipment group (see "Equipment groups").
- **Guesses:** the group switches hold for the whole group wherever they are written (ethiopia.txt writes
  `designer = yes` after the ideas, twice); repeated `equipment_bonus` / `research_bonus` blocks in one idea all apply
  (16 ideas write one block per equipment); `instant = yes` holds for its whole equipment block (it is often repeated
  after each stat). A `targeted_modifier` target may be a tag or a scope (`ROOT`, `event_target:...`,
  `JAP.<variable>`), resolved by the script VM.
- Original defects found: two `targeted_modifier` blocks without `tag` (denmark.txt, italy.txt; reported, dropped);
  ten ideas with `picture` twice, two with `removal_cost` twice, one with `modifier` twice (first kept, see "Duplicate
  keys inside one block"); unclosed braces in `SOV.txt`, `persia.txt` and `switzerland.txt` (see "Script syntax").
- **To measure:** what `level`, `cost` / `removal_cost = -1` and `instant` do; whether a `law` group allows exactly
  one idea; how a repeated group switch or bonus block behaves in game.
- Test: `crates/data/tests/ideas_characters_history.rs`

### Equipment groups
- Status: verified (documented, files load completely)
- Source: `common/equipment_groups/_documentation.md` (shipped): a group lists types, archetypes, categories or other
  groups under `equipment_type`, has an optional `description`, and can be an `equipment_bonus` target.
- Ours: `data::equipment_groups` stores the members as written; 24 groups load, every member resolves.
- Test: `crates/data/tests/ideas_characters_history.rs` (`equipment_groups_list_members`)

### Characters
- Status: verified (files load completely); role mechanics unmeasured
- Source: `common/characters/_documentation.md` (shipped: the `characters` root, `can_be_captured` with default yes,
  the scientist role with skills defaulting to level 1) and a key inventory of `common/characters/*.txt` (revision
  `8873ec77`) for the other roles.
- Ours: `data::characters` keeps name, gender, `can_be_captured`, portraits (`army` / `civilian` / `navy`, `large` /
  `small`), and the roles as written: country leader (one per ideology; ideology, `expire`, `id`, traits), advisor
  (slot, `idea_token`, name, ledger, costs, `can_be_fired`, traits, modifier, `research_bonus`), corps commander, field
  marshal and navy leader (skills, `legacy_id`, traits), scientist (desc, traits, skills). `instance = { ... }` blocks
  are kept as alternative versions of the character; their `allowed` trigger, which picks one, is deferred, as are the
  triggers and effects of roles (`visible`, `allowed`, `available`, `do_effect`, `on_add`, `on_remove`, `ai_will_do`)
  and `allowed_civil_war`. 5470 characters load with no unknown keys; every advisor slot is a character slot of an
  idea category, every advisor research bonus names a technology category.
- **Guess:** portraits written in two blocks (PER.txt) are both used. **To check:** which instance the original picks
  when several match, and what an absent `allowed` means for an instance.
- Original defects found: `name` twice in six characters / instances, `cost` twice in five advisors, `ledger` twice in
  four (first kept).
- Commander traits are checked against `common/unit_leader` and country leader ideologies against the ideology
  sub-types (see "Unit leader traits and skills", "Ideologies"). Country leader and scientist traits
  (`common/country_leader`, `common/scientist_traits`) are not loaded yet, so their names are not checked.
- Test: `crates/data/tests/ideas_characters_history.rs`

### Country history
- Status: files load completely; the file name rule is a guess
- Source: `history/countries/*.txt` (revision `8873ec77`, 364 files) and `documentation/effects_documentation.md`
  (`set_politics`, `set_popularities`: "If an ideology is not specified its popularity will be set to zero",
  `set_oob`: "replacing any previously registered OOB", `set_research_slots`, `recruit_character`,
  `set_grand_doctrine`, `set_sub_doctrine`, `set_fuel_ratio`, `add_ideas`, `load_oob`).
- Behaviour: a history file is an effect block run for its country at game start; dated blocks run at their date.
- Ours: `data::country_history` reads the plain top-level effects as start data: capital, OOB (`oob` / `set_oob`),
  research slots, convoys, stability, war support, fuel ratio, `starting_train_buffer`, `set_technology`,
  `set_politics`, `set_popularities`, `add_ideas`, `recruit_character`, grand doctrines and sub-doctrines. Everything
  else (`if`, variables, scope blocks, other effects, dated blocks) is deferred; only the dates are kept. A plain value
  written twice is taken from the last one, because effects run in order (`set_convoys`, `set_stability` repeat in six
  files). `set_popularities` with variable values (PER) is deferred, leaving the plain value empty. 364 histories load
  with no unknown keys; every tag, capital, technology, idea (or advisor `idea_token`: `add_ideas =
  SOV_genrikh_yagoda`) and character they name exists.
- **Guesses:** the tag is the first three characters of the file name (all base game files start with the tag; two
  use an irregular separator, `HBC  - Hebei-Chahar.txt`, `KLT -Kalat.txt`); a second file for the same tag is
  ignored (none in the base game); `OOB` in upper case (AFA, ALB) means `oob`. Note that an `if` elsewhere in the file
  may still change a plain value when the script VM runs.
- Starting order of battle and technologies (2026-12-07): the exception to "plain effects only", because 29 countries
  (GER, SOV, ...) choose their order of battle by DLC, and many set technologies the same way.
  `CountryHistory::start_script` keeps the undated top-level `set_oob` and `set_technology` effects and the `if`
  chains containing them, in file order; `CountryHistory::start` runs them (the last order of battle wins;
  technologies are listed in the order run, a later entry for a technology winning). Flow control from the wiki
  ("Effect", "Triggers", read 2026-12-07): an `if` without `limit` is true; `else_if` / `else` continue a chain nested
  inside the preceding `if` / `else_if` or right after it, the unnested ones used where both exist; limits are AND,
  `OR` any, `NOT` none (NOR); evaluation stops at the deciding trigger. Only `has_dlc` is evaluated (true for every
  DLC present, see "DLC present"); any other trigger in a deciding position is reported as unknown. **Guess:** the
  keys `if`, `else_if`, `else`, `limit`, `AND`, `OR`, `NOT` are read without regard to case (files write `IF`,
  `ELSE_IF`). With the installed game (`0fd124c5`) every one of the 132 histories that sets an order of battle
  resolves, with all DLC and with none; GER takes `GER_1936` without DLC and `GER_1936_nsb` with No Step Back. Other
  effects inside those `if` blocks (`create_equipment_variant`, characters, ideas, ...) are still deferred.
- Test: `crates/data/tests/ideas_characters_history.rs`, `crates/data/tests/start_oob.rs`

### Continents
- Status: verified from the files; how the original treats a bad index is unmeasured
- Source: `map/default.map` (`continent = "continent.txt"`), `map/continent.txt` (`continents = { europe ... }`,
  7 names), last column of `map/definition.csv` (values 0..7; 0 is used by all 3132 sea provinces, 77 lakes and one
  land province).
- Ours: `data::continents` keeps the names in order; index `i` of `definition.csv` is the `i`-th name (1-based), `0`
  is none. A repeated name keeps its position (reported). Every index in the base game resolves.
- Test: `crates/data/tests/map_and_military.rs` (`continents_are_indexed_from_one`)

### Adjacencies
- Status: file shape verified; crossing and rule mechanics unmeasured
- Source: `map/adjacencies.csv` (its header names the columns `From;To;Type;Through;start_x;start_y;stop_x;stop_y;
  adjacency_rule_name;Comment`; 251 lines, ended by a `-1;-1;;...` line), `map/adjacency_rules.txt` (its top comment
  describes the contested / enemy / friend / neutral selection and the optional `is_enemy` / `is_friend` /
  `is_neutral` triggers), paths from `map/default.map`.
- Ours: `data::adjacencies` reads `Type` as `sea` (151), `impassable` (93) or empty (7: the straits, which only attach
  a rule), `Through` and coordinates with `-1` as none, the rule name and the comment (which may contain `;`). Rules
  keep the four passage tables (army, navy, submarine, trade), `required_provinces`, `icon` and `offset`; the
  triggers (`is_disabled`, `is_friend`, ...) are deferred. Every province, through-province and rule named exists;
  every sea crossing has a through-province. 251 adjacencies and 9 rules load with no unknown keys.
- **Guesses:** the first line is a header when its first column is not a number; reading stops at the `-1` line
  (lines after it are reported; none exist); lines starting with `#` are comments; a missing passage table means
  nothing may pass (none is missing in the base game). **To check:** what an empty `Type` means for movement.
- Test: `crates/data/tests/map_and_military.rs` (`adjacencies_and_rules`)

### Strategic regions
- Status: file shape verified; weather mechanics unmeasured
- Source: `map/strategicregions/*.txt` (304 files, one region each): `id`, `name`, `provinces`, `naval_terrain`
  (63 sea regions), `static_modifiers` (10 regions, `water_modifier_shark_infested = always`, a modifier defined in
  `common/modifiers/00_static_modifiers.txt`), `weather = { period = { ... } }` (12 periods each).
- `between = { a.b c.d }` is read as a *zero-based day.month*. Evidence from the files: every region has the same
  twelve ranges, `0.0 30.0`, `0.1 27.1`, `0.2 30.2`, `0.3 29.3`, ..., `0.10 29.10`, `0.11 30.11`, that is, the
  length of each month minus one (February ends on 27, April on 29). The text is split at the dot, not read as a
  number (`0.10` is November, `0.1` is February).
- Ours: `data::strategic_regions` stores the periods with the temperature range and the phenomenon weights as written
  (`no_phenomenon`, `rain_light`, `rain_heavy`, `snow`, `blizzard`, `arctic_water`, `mud`, `sandstorm`,
  `min_snow_level`). Every province except 0 is in exactly one region, every region province exists, every
  `naval_terrain` is a terrain category. How the weights become weather is not modelled yet.
- `map/supplyareas/` holds one file (`supply_area` id 1), apparently left from the supply system that supply nodes
  replaced; it is not loaded. **To check:** whether the original reads it at all.
- Test: `crates/data/tests/map_and_military.rs` (`strategic_regions_and_weather`)

### Railways and supply nodes
- Status: file shape verified; supply mechanics unmeasured
- Source: `map/railways.txt` (924 lines `level count province...`, levels 1 to 4, one more line commented out with
  `#`) and `map/supply_nodes.txt` (727 lines `level province`, all level 1). Neither is named in `default.map`.
- Ours: `data::supply` keeps railways as ordered province lists with their level, and nodes with level and province.
  A line whose count does not match the provinces given, or with fewer than two provinces, is reported. Every railway
  and node province is a land province. Whether consecutive railway provinces are neighbours is not checked (that
  needs the province bitmap).
- **Guess:** `#` starts a comment, as in script files.
- Test: `crates/data/tests/map_and_military.rs` (`railways_and_supply_nodes`)

### State supply
- Status: **measured** 2026-12-11 (oracle O10, game rev `0fd124c5`, 8 states, every line reproduced by
  `crates/sim/tests/supply_real.rs`); implemented in `sim::supply` (stage 1, availability only)
- What the supply map mode tooltip shows for a province: "Supply from the region" = infrastructure + population +
  base value + victory points, and "Supply from hubs".
- **Infrastructure:** `NSupply.INFRA_TO_SUPPLY` (0.3) × infrastructure level (Hannover 4 → 1.20, Königsberg 3 → 0.90,
  Sichuan 2 → 0.60, Iceland 1 → 0.30).
- **Population:** `NSupply.AVAILABLE_MANPOWER_STATE_SUPPLY` (0.18, "factor for state supply from max manpower
  (population)") per million of the state's `manpower`, linear (the wiki's slide from 0.3 to 0.18 per million is not
  what this build does): Hannover (2 438 286) 0.43, Franken (2 508 159) 0.45, Königsberg (2 140 234) 0.38, Rhineland
  (6 144 743) 1.10, Chongqing (31 777 980) 5.72, Iceland (115 870) 0.02. The game's screens cut digits (they do not
  round) and every pair fits that. A second define, `NON_CORE_MANPOWER_STATE_SUPPLY` (0.2, "when controlled by an
  occupier"), is used when the controller is not the owner: **guess**, not measured.
- **Base value:** the state's `local_supplies` × `SUPPLY_BASE_MULT` (0.2): Pommern 3.0 → 0.60, WestPrussen 7.0 → 1.40
  (a line "Base value" in the tooltip; states with 0 show none).
- **Victory points:** **per victory point province** `VP_TO_SUPPLY_BASE` (0.2) + `VP_TO_SUPPLY_BONUS_CONVERSION`
  (0.05) × its victory points, summed over the state's VP provinces: 1 → 0.25, 2 → 0.30, 5 → 0.45, 10 → 0.70,
  20 → 1.20 (Hannover 10+5+2+1 → 1.70). The wiki says 0.2 once per state plus 0.05 × the state's total points; that
  does not fit (Franken 10+2+2 points → 1.30, not 0.2 + 0.7).
- The line "Total" is the sum shown rounded to one decimal (Hannover 1.20 + 0.4389 + 1.70 = 3.34, shown 3.30; the
  province's "remaining supply" 13.96 = 10.62 hubs + 3.34 uses the exact sum).
- **Division demand:** the sum of the battalions' `supply_consumption` times a country factor. Germany's tooltip
  showed 0.90 for a motorised infantry division (stats 0.785) and 4.17 for three armoured divisions (3 × 1.21): both
  are × 1.15, and Germany's history sets `GER_military_supply_consumption_factor = 0.15` (a script variable behind a
  modifier; the script layer does not read it yet, so ours is the bare sum). The two `SUPPLY_NEED_FACTOR` defines
  are the air force's (0.28) and navy's (1).
- Division start: `army_current_supply_ratio=72` and `max_supply` 108 / 156 in the start save (hours of stored supply;
  `SUPPLY_GRACE` is 72). Not modelled: ours has no stored supply.
- Hub tooltip lines seen: "Level of railway network 2/3, Königsberg — Königsberg, throughput 20 / 25, limited by
  railway level" (15 + 5 per level: `RAILWAY_BASE_FLOW` 10 + `RAILWAY_FLOW_PER_LEVEL` 5, level 1 is 15); the throughput
  cap is not modelled.
- **Implemented (`sim::supply`, stage 1):** state supply as above for the divisions of the state's controller (plus the
  victory provinces the country holds), shared evenly by its divisions in the state; hub supply (next section); a
  division's **supplied fraction** `min(1, (state share + hub share) / demand)` each hour in `World::supply`. Nothing
  reads the fraction yet: no penalties to speed, organisation, attack or defence (their maxima are `OUT_OF_SUPPLY_*`,
  `SUPPLY_ORG_MAX_CAP`, `COMBAT_SUPPLY_LACK_*`; how they scale with the fraction is unmeasured).
- **Guesses:** an occupier's population factor; the capital province is the capital state's province with the most
  victory points; state supply goes to the controller's divisions only, no split of a contested state; surplus supply is
  not passed to other divisions; hub tables are recomputed once a day (the original does it continuously); static
  infrastructure and manpower (no building changes, no damage).
- **Known gap for the effects step:** overseas and allied divisions fall short at the start (e.g. 37 of 57 Japanese,
  21 of 43 Italian divisions; Germany none), because naval supply, allied supply sharing and rivers as railways
  are not modelled. Do not turn the fraction into penalties before those exist.

### Stored supply
- Status: gain **measured** 2026-12-11 (oracle O12, partial: interrupted by a power cut; series in
  `oracle/data/o12_stored_supply.tsv`, 48 rows over 17 days, the same for all 30 German divisions); loss when short of
  supply **not measured**
- The save's `army_current_supply_ratio` is in **hours**: 72 at the start (`NMilitary.SUPPLY_GRACE`), `max_supply` 108
  (1.5 × the grace: the wiki's "150%") in every German division. A fully supplied division gains `supply_gain` hours
  each hour, and `supply_gain` itself rises by `ARMY_SUPPLY_RATIO_SPEED_GAIN_PER_HOUR` (0.01) each hour up to
  `ARMY_MAX_SUPPLY_RATIO_GAIN_PER_HOUR` (0.15): 72, 72.01, 72.03, 72.06, 72.10, ... 73.05 after 14 hours, 77.4 on the third
  day, 108 after about 12 days. `ARMY_SUPPLY_RATIO_STARTING_GAIN` (0) is the gain at the start.
- Control of a state set to another country at **peace** (`setcontroller FRA` on a German state and a German province,
  3 divisions) did not change a division's series: supply does not stop at the border of a country not at war with
  you. Not yet understood what the game does there; ours cuts supply at any foreign controller.
- Some divisions of other countries have `max_supply` 156 (242 of 1218): not explained (the wiki ties +48 hours to
  special forces technologies); ours uses 108 for all.
- **Guess (not measured):** short of supply the gain falls back to the starting gain and the stored hours fall by
  `(1 - fraction) × grace / 24` an hour (the define's comment: "they will lose up to 100% supply every day depending
  on how bad supply flow is", with 100% = the grace).
- Implemented in `sim::supply` (`StoredSupply`, `World::supply_store`); the gain is tested against the saves'
  series (`crates/sim/tests/supply_real.rs`, `stored_supply_o12`). Nothing reads the stored hours yet.
- **Not measured, so not modelled:** how the stored hours and the hour's fraction together set the penalties (speed,
  organisation and its cap, attack, defence, attrition), and how fast a division cut off in war loses its store. The
  next oracle (O12 part 2) needs a war: the console has `no_wargoal`, but declaring it needs the diplomacy window
  (right click on a country of the map, then its buttons); `effect <tag> <scripted_effect>` only runs scripted
  effects by name.

### Supply hub flow (partial)
- Status: **approximation** (first version in `sim::supply`, 2026-12-11); 18 samples (`oracle/data/o11_hub_samples.tsv`),
  two capitals (Berlin, Reykjavik), formula not pinned. `crates/sim/tests/supply_real.rs` (`hub_flow_o11`) keeps our
  capital flow within 0.2 of every sample (worst 0.18).
- **Implemented as:** the hub gives `START` in its own province, entering the i-th province costs
  `(start_penalty + added_penalty × (i - 1)) × (1 - SUPPLY_FLOW_DROP_REDUCTION_AT_MAX_INFRA × infrastructure / maximum)
  × (1 + terrain supply_flow_penalty_factor)` with the infrastructure of the state the flow leaves, the cheapest
  path counts, a flow under `SUPPLY_FLOW_REDUCTION_THRESHOLD` (0.1) is dropped. Capital: `START` = 5.0 + 5 × 0.34 =
  6.70, penalties 0.5 and 1.2. Node: `START` = 2.8 + 0.34 × the weakest railway link to the capital, penalties 0.5 and
  0.7. Checked on the tooltips: Stettin 3.82 in its own province (level 3); Dresden's hills neighbour 573 shows 3.45, ours 3.40; our
  railway levels agree with the tooltips (Stettin, Dresden, Magdeburg, Zelov 3, Rostock 2). The sum over hubs reaches
  Berlin's neighbourhood within 0.7 of the tooltips' totals (375: ours 12.61, game 11.95; Greifswald 7.00, 7.03).
- **Guesses, all in the code's header:** the capital's and a node's `START` formulas (the capital's fits two countries,
  a node's three nodes); terrain as a multiplier (the defines' logistic distance curve is not used: it is not
  identifiable from 18 samples); rivers neither slow flow (`SUPPLY_FLOW_PENALTY_CROSSING_RIVERS`) nor carry a railway
  (`RIVER_RAILWAY_LEVEL`); flow only through provinces the hub's country controls (no allies); a node counts only
  while railway links controlled provinces to the capital (no conversion cooldown `RAILWAY_CONVERSION_COOLDOWN`); no
  railway throughput limit; no weather, motorisation, damage, air or naval supply.
- Cost (`example bench`, idle January 1936, 1204 divisions, release build): the daily hub tables take about 9.5 ms (22 ms
  before the flows ran on arrays instead of maps; the result is identical on every country, tested), the hourly
  fractions about 1.7 ms; the mean is 2.0 ms an hour against the original's 6 ms for `SUPPLY` (not like for like). The
  hourly part still looks up several maps per division (an index by province is future work).
- The tooltip with Ctrl held lists, per province, how much each hub gives ("6.18 from Berlin"), up to six hubs; a hub
  that gives about nothing is not listed (Berlin is absent 4 steps out).
- **The capital hub gives 6.70 in its own province in both countries**, though their factory counts differ widely
  (so the factory formula of `NSupply` is the node's capacity, not this number). 6.70 = `CAPITAL_INITIAL_SUPPLY_FLOW`
  (5.0) + 5 × `NODE_FLOW_BONUS_PER_RAIL_LEVEL` (0.34) is a guess that fits; Reykjavik has no railway at all.
- It falls with each province: Reykjavik (mountain, infra 1) 6.70, 6.21 / 6.02, 4.36, 1.42; Berlin (infra 3 to 4)
  6.70, 6.18 to 6.33, 4.89 to 5.00, 2.50 to 2.69, then nothing. The drop per step (0.49, 1.85, 2.94 at Reykjavik)
  is close to `CAPITAL_STARTING_PENALTY_PER_PROVINCE` 0.5 + `CAPITAL_ADDED_PENALTY_PER_PROVINCE` 1.2 per step already
  taken (0.5, 1.7, 2.9): **a guess, not proven**.
- Reykjavik's two first-step provinces differ by 0.19 (6.21 and 6.02) with the same terrain and infrastructure:
  fits `SUPPLY_FLOW_PENALTY_CROSSING_RIVERS` (0.20) for a river between two provinces. Not checked against
  `rivers.bmp`.
- Berlin's forest provinces on a level 3 railway give more at step 1 (6.33) than a plains province on level 2 (6.18),
  although forest has a flow penalty (0.08) and plains none: the railway level or infrastructure must enter. Open.
- **Fit** (`crates/sim/examples/hubfit.rs`: cheapest path over our province graph, step i costs
  `(a + b(i-1)) × (1 - c × infra/5)` plus a terrain term, coordinate descent on the 18 samples; run 2026-12-11):
  - The infrastructure that counts is that of the state the flow **leaves** (wiki, and the fit improves from SSE
    0.19 to 0.074 when it is used instead of the destination's).
  - Free fit: a 0.60 to 0.65, b 1.33, c 0.37 to 0.38, largest error 0.15 of 6.70 (2 %). With the defines' own values
    (a 0.5, b 1.2, c 0.3) and terrain `supply_flow_penalty_factor` added as a multiplier the error is 0.1 on average
    (SSE 0.16): the structure is right, the numbers are not pinned.
  - The terrain weight comes out negative or zero in every form (additive, multiplicative, scaled by the logistic
    curve of the defines, with and without its 0.25 floor), and the railway weight is zero: **18 samples cannot
    separate terrain, rivers and railways.** Treat the fit as a first approximation, not as canon.
- Next: samples that isolate one thing at a time (a river edge, a hills or marsh province, a province on a level 5
  line), read with the pointer exactly on the centre; `rivers.bmp` edges for the river term; a node hub (flow 2.8).

### Ideologies
- Status: files load completely; effects unmeasured
- Source: `common/ideologies/00_ideologies.txt` (4 ideologies; its comments explain `can_be_randomly_selected`,
  `ai_<x> = yes`, `ai_ideology_wanted_units_factor`, `ai_give_core_state_control_threshold`).
- Ours: `data::ideologies` keeps sub-types, `dynamic_faction_names`, colour, `rules` (yes/no), `modifiers` and
  `faction_modifiers` (read like idea modifiers), the four numbers and the yes/no switches
  (`can_host_government_in_exile`, `can_collaborate`, `ai_*`). Every country leader ideology in `common/characters`
  is a sub-type; every ruling party and popularity in `history/countries` is an ideology.
- Test: `crates/data/tests/map_and_military.rs` (`ideologies_with_types_and_rules`)

### Combat tactics
- Status: file loads completely; tactic selection unmeasured (needed by milestone M4)
- Source: `common/combat_tactics.txt` (55 tactics, 5 phases). Its comments: tactics must start with `tactic_` to
  work with technologies; `phase = no` (in triggers) is the standard phase; `phase = X` in a tactic "changes phase
  to" X.
- Ours: `data::combat_tactics` keeps `phases`, and per tactic `is_attacker`, `active`, `base = { factor }`,
  `picture`, `countered_by`, `phase`, `display_phase`, `only_show_for` and the numbers `attacker`, `defender`,
  `combat_width`, `attacker_movement_speed`, `attacker_org_damage_modifier`, `defender_org_damage_modifier`, as
  written. `trigger` and the `modifier` blocks inside `base` are deferred. Every counter tactic exists, every phase is
  declared, every `only_show_for` is a country.
- **Guesses:** `phase = no` as a tactic's own key (`tactic_cc_withdraw`, `tactic_tw_intercept`) returns the battle to
  the standard phase; every top-level block except `phases` is a tactic, whatever its name.
- Test: `crates/data/tests/map_and_military.rs` (`combat_tactics_and_phases`)

### Unit leader traits and skills
- Status: files load completely; trait and skill effects unmeasured
- Source: the schema comment at the top of `common/unit_leader/00_traits.txt` (shipped: the trait keys, parents and
  their shorthands `any_parent` / `all_parents`, `num_parents_needed` "defaulted to 1", `gui_row` / `gui_column`),
  and a key inventory of `common/unit_leader/*.txt` (revision `8873ec77`) for keys the comment does not list
  (`unit_type`, `allowed_ship_equipments`, `leader_default_proximity_offset`, `unit_trigger`, `country_trigger`,
  `slot` and the three advisor traits).
- Ours: `data::unit_leader` reads `leader_traits` (196 traits) and the seven skill tables `leader_skills`,
  `leader_attack_skills`, ... (169 levels, `<level> = { cost type modifier building_module_modifier }`). Trait
  modifier blocks may hold terrain blocks (`desert = { movement = 0.1 }`), stored per terrain. Triggers, effects and
  weights are deferred. Every trait named by a parent, an exclusion, `trait_xp_factor` or a commander role exists;
  every sub-unit and ship equipment named exists; every advisor slot is a character slot; every terrain is a terrain
  category or a terrain-like situation (`river`, `fort`).
- Original defects found: `ARG_juan_tonazzi` lists `trait_cautious,` (the comma becomes part of the token, so the name
  does not resolve); `PHI_okawachi_denshichi` gives a navy leader `navy_fleet_logistics_2`, an advisor trait that is
  not a unit leader trait. **To check:** whether the original ignores both.
- Test: `crates/data/tests/map_and_military.rs` (`leader_traits_and_skills`)

### Country leader traits
- Status: verified (files load completely); trait effects unmeasured
- Source: `common/country_leader/*.txt` and a key inventory of them (revision `8873ec77`). No shipped documentation
  covers them.
- Ours: `data::country_leader` reads `leader_traits`: 2180 traits of country leaders, political advisors and military
  advisors (one table for all three). A trait keeps `random`, `sprite`, its inline country modifiers (values may name
  a constant of the file, `@tier3_cp_cap_increase`), `custom_modifier_tooltip`, `hidden_modifier`,
  `targeted_modifier`, `equipment_bonus` and `ai_strategy = { type id value }`; `ai_will_do` is deferred. Every trait
  named by a character's `country_leader` or `advisor` role, by an idea's `traits` and by a unit leader trait's
  advisor traits exists; every equipment bonus names equipment; every `ai_strategy` id is a country.
- **Guesses:** `random = no` (1846 traits; 24 say `yes`) keeps the trait away from randomly generated leaders; nothing
  shipped says what it does. Every number that is not one of the keys above is a country modifier.
- Original defects found: five traits of `00_traits.txt` are defined twice (`devoted_trotskyist`,
  `pan_africanist_socialist`, `inventive_genius` identically; `PRC_multi_talented_diplomat_lar` and
  `PHI_radical_leader` with different contents); the first is kept (see "Evaluation order of files and duplicate
  definitions"). A `PER` country leader lists `ayatollah_trait`, which no file defines. **To check:** which copy the
  original uses, and whether it ignores the unknown trait.
- Test: `crates/data/tests/politics_and_doctrines.rs` (`country_leader_traits`)

### Doctrines
- Status: verified (documented, files load completely); doctrine mechanics unmeasured
- Source: the `_documentation.md` files shipped in `common/doctrines` and in each of its directories `folders`,
  `grand_doctrines`, `tracks`, `subdoctrines` (concepts, every key, "milestones are in the same order as the tracks",
  reward `mastery` overriding `NDefines.NDoctrines.DEFAULT_REWARD_MASTERY`, `xor` within a folder), and a key
  inventory of the files (revision `8873ec77`).
- Ours: `data::doctrines` reads 4 folders, 12 grand doctrines, 14 tracks and 95 subdoctrines (`subdoctrines` with its
  sub-directories). Grand doctrines, milestones, subdoctrines and rewards share the activation effects: inline country
  modifiers or a `modifiers` block, `enable_tactic`, `<sub-unit or category> = { <stat> }` (read as technology unit
  stats), `equipment_bonus`, and `effect` (deferred). Rewards are named blocks in the files (`cavalry_charge = { }`),
  although the documentation's example shows anonymous ones; its note gives the localisation keys as
  `<subdoctrine>_<reward>`. Triggers and AI weights (`allowed`, `available`, `visible`, `active`, `ai_will_do`) are
  deferred. Every grand doctrine has one milestone per track; every folder, track, `xor` subdoctrine, combat tactic,
  sub-unit, category, terrain, equipment bonus target and mastery equipment type named exists.
- **Guesses:** six rewards in `navy_capital_subdoctrines.txt` write `modifier = { ... }` where the documentation says
  `modifiers`; both are read as modifier blocks. Files of `subdoctrines/` are taken in evaluation order by file name
  across the sub-directories (names are unique, so the order matters only for redefinitions).
- **To measure:** mastery gain (manpower contribution, `multiplier`), reward unlocking, XP costs with
  `*_doctrine_cost_factor`, whether the `modifier` spelling applies in game.
- Test: `crates/data/tests/politics_and_doctrines.rs` (`doctrines_folders_tracks_and_rewards`)

### Script constants (`@name`)
- Status: guess
- Source: `01_landmark_buildings.txt` defines `@landmark_repair_speed_factor = 0.15` at the top and uses it in the
  same file. Seven files of `common/technologies` define constants inside the `technologies` block (`@1936 = 2`, used
  for research screen positions); `@1936` is defined in three of them, and no file uses a constant it does not define,
  consistent with file scope. The wiki could not be consulted (its pages served a bot challenge).
- Ours: `data::source::Constants` treats constants as local to the file that defines them, first definition kept;
  an unknown constant is reported, inline math `@[ ... ]` is reported as unsupported. **To check:** scope (file vs.
  folder vs. global) and redefinition behaviour.
- Test: `crates/data/tests/buildings.rs` (`constants_are_local_to_their_file`)

### Localisation precedence
- Status: guess
- Source: files under `localisation/**/replace/` exist to override keys, which suggests that ordinary duplicates do
  not override.
- Ours: `replace` files first, then the rest in evaluation order; the first definition of a key wins.
- Test: `crates/data/tests/loaders.rs` (`localisation_lines_and_precedence`)

### Calendar
- Status: verified (oracle observation by the maintainer, game 1.20.0.0, revision `8873ec77`)
- Source: observed in the running original: 1936 has no 29 February (28 February is followed by 1 March), and the
  clock shows midnight as `24:00`, followed by `1:00` of the next day (there is no `0:00`). Earlier hypotheses
  agreed: the pdx.tools parser author (https://pdx.tools/blog/a-tour-of-pds-clausewitz-syntax/) and a Paradox forum
  thread say Clausewitz dates have no leap years; no file of the base game uses 29 February; history files use hours
  `1` and `12` (`1936.11.9.1`, `START_DATE = "1936.1.1.12"`), never `0` or `24`.
- Ours: `sim::time::GameTime` counts hours from a midnight; every year has 365 days, February 28. Dates are shown
  with hours 1..=24, and the midnight that ends day `D` is `D` hour 24 (`to_date`, `Display`). Reading a date, hour 24
  and hour 0 are both accepted and mean that same midnight (`D.0` = `(D-1).24`); most history dates carry no hour,
  i.e. hour 0. 29 February and hours above 24 are rejected as invalid dates.
- **Guess:** that a date written with hour 0 or without an hour means the midnight *before* that day (and not, for
  example, hour 1 of it). For history this only matters for entries dated on the start day itself.
- Test: `crates/sim/src/time.rs` (`midnight_is_shown_as_hour_24_of_the_day_it_ends`, `invalid_dates_are_rejected`)

### Clock pulses
- Status: guess
- Source: none yet for timing. `common/on_actions/_documentation.md` lists `on_daily`, `on_weekly`, `on_monthly` (and
  `_TAG` variants), so the original has these pulses; when they run relative to the hour, and from which day weeks
  are counted, is not documented and unmeasured.
- Ours: each hour, commands due at that hour execute first, then hourly systems, then daily (at each midnight, shown
  as `24:00`), monthly (the midnight before the 1st) and yearly (the midnight before 1 January) systems. No weekly pulse yet: it is added with the script layer
  (M5), after measuring which day of the week `on_weekly` fires on. A game starting at 12:00 therefore has its first daily pulse 12 hours in.
- Test: `crates/sim/src/time.rs` (`pulses`)

### Start of a game
- Status: state owners **measured** (oracle O8 start save, 2026-12-10: all 1081 states); guess for the controller
  rule; the start date is read from data
- Source: `NDefines.NGame.START_DATE` (`common/defines/00_defines.lua`); `history/states/*`; `transfer_state_to`
  and `transfer_state` "set owner and controller" (`documentation/effects_documentation.md`).
- Measured (O8): the start save (1 January 1936 12:00, all DLC) gives Chengdu (1041) to Sichuan through its
  `1936.1.1 = { IF = { limit = { has_dlc = ... } transfer_state_to = SIC } }` block and Belgian Congo to COG through
  an undated `IF` of the state history: the undated history runs with its `if` chains, then the dated blocks up to
  the start date. With that, all 1081 owners of the save equal ours. Countries that own no state (CSA, SER, ...,
  26 with an order of battle) have no divisions and no production lines in the save; the Chinese warlords that the
  dated blocks create have the save's numbers of divisions (SIC 35, GDC 14, XIC 17, HBC 14).
- Ours: `sim::World::from_database` starts at the define's date; each state's owner and controller come from
  `owner`, `controller`, `transfer_state_to`, `TAG = { transfer_state = PREV }` and `if` chains with `has_dlc` (or
  `is_tutorial`) limits, undated then dated up to the start (`StateHistory::control_at`); a state with an owner and
  no `controller` is controlled by its owner (guess). Only countries owning a state get their orders of battle'
  divisions and starting production lines.
- Not yet: the other effects of dated blocks (cores, buildings of a later start).
- Test: `crates/data/tests/loaders.rs` (`state_control_at_the_start`), `crates/sim/tests/determinism.rs`
  (`real_game_runs_reproducibly`)

### Occupation: province and state control
- Status: **measured** by oracle O9 (2026-12-10, `setcontroller` console command in a 1936 game, plain-text saves
  and screenshots); implemented 2026-12-11
- Measured: the save keeps a province's `controller` only where it differs, and a state's `controller` only where it
  differs from its owner (the owner never changes by occupation). A state is controlled by the country that controls
  **more than half of its victory points** (Ethiopia's state 271, VP 5+1: Italy holding only the 5-point capital
  took it; state 835, VP 2+3+1: Italy holding 3 of 6 points (either way) did not, 4 of 6 did, 4 of 6 provinces with
  1 point did not; dropping back to 3 of 6 returned it at once). The owner of a state controlled by another country
  cannot use its military factories (Albania's only factory, state 44 fully occupied: `active_factories` empty, its
  slots decaying; one province of seven occupied: still used; Ethiopia lost both factories of state 271 the same
  way). Provinces with the owner's divisions in them were taken back; provinces controlled in peacetime (Italy in
  Albania) returned to the owner. The political map fills an occupied province with the controller's colour, no
  stripes, with a dark band along its edge like a country border (shots in `cf_oracle_shots`, not committed).
- Not measured: states without victory points; whether the occupier gains the factories; three or more controllers.
- Ours (`sim::control`): when a division takes a province (`World::province_control`), its state's controller is
  recomputed by the rule above from the undated victory points (`Territory`); the owner keeps the state; military
  factories go to whoever owns and controls a state, so the owner of an occupied state loses them and the occupier
  does not gain them (unmeasured). The political map (`render::PoliticalLayout`) fills each land province with its
  controller's colour. **Guess:** a state without victory points goes by more than half of its provinces.
- Test: `crates/sim/src/control.rs` (`oracle_o9_more_than_half_of_the_victory_points`), `crates/sim/tests/slice.rs`
  (`taking_most_victory_points_takes_the_state_and_its_factories`), `crates/sim/tests/slice_real.rs` (state 271)

### Random numbers and the state hash
- Status: knowingly-different (by design)
- Source: the original's generator is not observable in detail and must not be copied; console commands
  `random_seed` and `SetRandomCount` (`documentation/console_commands_documentation.md`) show it is a seeded,
  counted generator.
- Ours: PCG32 (XSH RR) by M. E. O'Neill, checked against the reference implementation's output; the generator is
  part of the world state. The state hash is FNV-1a 64 over explicitly ordered little-endian bytes. Results are
  meant to be statistically like the original, never draw-for-draw identical.
- Test: `crates/sim/src/rng.rs`, `crates/sim/src/hash.rs`, golden hashes in `crates/sim/tests/determinism.rs`; CI
  (`.github/workflows/ci.yml`) reproduces them on Linux, Windows and macOS (ARM), first on commit `42359e1`.

### Division statistics
- Status: **verified** (oracle O3 and O3b, revision `8873ec77`, 2026-11-22) for two templates of Germany at game
  start; other templates and the effect of technology are still to be checked
- Source: community wiki, "Division" (https://hoi4.paradoxwikis.com/Division, read 2026-11-21): organisation is the
  average of the battalions; armor and piercing are 40% of the highest battalion plus 60% of the average of all
  battalions and companies; hardness is the average of the line battalions. `NDefines.NMilitary.ARMOR_VS_AVERAGE =
  0.4` ("how to weight in highest armor & pen vs the division average") gives the 40%. Sub-unit values written with
  the same key as an equipment stat are factors on the equipment (see "Sub-unit stats are modifiers on top of
  equipment"). `battalion_mult = { category = X <stat> = N add = yes }` (e.g. `common/units/engineer.txt`) changes
  other battalions of category `X`.
- Oracle O3: the division designer (Germany, 1936.1.1, vanilla plus the oracle mod) showed for "Infanterie-Division"
  (9 infantry, engineer and artillery support): speed 4.0, HP 227.2, organisation 50.9, recovery rate 0.28, recon
  0.0, suppression 13.5, weight 4.7, supply use 0.72, average reliability 88.6%, soft attack 70.0, hard attack 11.0,
  air attack 0.0, defense 227.7, breakthrough 36.5, armor 0.0, piercing 4.4, initiative 0.00%, entrenchment 3.8,
  width 18, manpower 9600, training time 120, equipment: artillery 12, infantry equipment 910, support equipment 30.
- Oracle O3b: a new template of one infantry battalion and artillery support showed speed 4.0, HP 25.2,
  organisation 30.0, recovery rate 0.20, suppression 1.5, weight 0.6, supply use 0.22, average reliability 85.0%,
  soft attack 19.0, hard attack 2.0, defense 27.5, breakthrough 8.0, armor 0.0, piercing 4.7, entrenchment 0.0,
  width 2, manpower 1300, training time 120, equipment: artillery 12, infantry equipment 100.
- Oracle O6: the division designer (Germany, 1936.1.1, all DLC) showed "Panzer-Division" (4 light tank battalions
  with Panzer II, 2 motorized; engineer, recon and artillery support) as speed 8.6, HP 72.6, organisation 22.2,
  soft attack 92.9, hard attack 25.1, defense 102.9, breakthrough 112.8, armor 17.4, piercing 14.7, hardness 56.6%,
  width 12. All match (`oracle_o6_tank_designs`) once two rules are added: a sub-unit with `transport` takes its
  speed from that equipment only (the motorized battalions move at their trucks' 12 km/h, not their rifles' 4; the
  division's 8.6 is the tanks'), and equipment `scaled_by_reliability` stats count times the equipment's
  reliability (up to 100%): a battalion's HP is its own `max_strength` plus the equipment's scaled `max_strength`
  times `1 + own max_strength`. That gives 2 + 0.5 × 0.91 × 3 = 3.365 for a Panzer II battalion (designer 3.3,
  division 67.2 + 4 × 1.365 = 72.66) and the three values of the 1.19 patch notes (2 → 3.5, 0.5 → 1.25,
  0.1 → 0.65 at 100%); the 100% cap is read from their wording "For 100%+ Reliability".
- Ours: `sim::division`. A battalion takes each needed equipment type's stats once (not times the amount), sums
  them over the types and applies `1 + modifier`; `battalion_mult` with `add = yes` adds its value to every
  battalion of the category (engineer: 2 + 9 × 0.2 = 3.8 entrenchment, O3); the division sums attacks, defense,
  breakthrough, HP, width, manpower, suppression, recon, entrenchment, initiative, weight and supply use;
  organisation is averaged over line battalions **and** support companies (O3: 50.9, O3b: 30.0; line only would be
  60); armor and piercing use the average over all battalions and companies (O3b: 0.4 × 5 + 0.6 × 4.5 = 4.7, line
  only would be 4.4); speed is the slowest battalion, skipping `affects_speed = no`. Every value we compute matches
  O3 and O3b.
- **Display:** the designer truncates to the decimals it shows: piercing 0.4 × 5 + 0.6 × 45/11 = 4.4545 is shown as
  4.4 (O3), and O3b rules out the other explanation (a line-only average). Inferred from one value.
- **Guesses:** `battalion_mult` without `add = yes` multiplies by `1 + N`; that with several equipment types the
  slowest sets the speed (when no `transport` is written) and the hardest sets the hardness; that the equipment
  amount does not scale stats.
  O3 does not tell whether Germany's 1936 technologies change these numbers (none of the values differ from the
  no-technology computation). **Not computed yet:** technology, doctrine and country modifiers (M5),
  `regimental_support`, training time, equipment totals, experience. Recovery rate and average reliability: see
  "Organisation regain".
- Test: `crates/sim/tests/division.rs` (asserts the O3 and O3b values with the designer's truncation)

### Land combat resolution
- Status: wiki-only (rules); first oracle measurements recorded (O2); plan and the full list of hypotheses in
  `docs/M4_LAND_COMBAT.md`
- Source: community wiki, "Land battle" (https://hoi4.paradoxwikis.com/Land_battle, page tagged 1.15, read
  2026-11-21). Every define it quotes exists in revision `8873ec77` with the quoted value (for example
  `BASE_CHANCE_TO_AVOID_HIT = 90`, `CHANCE_TO_AVOID_HIT_AT_NO_DEF = 60`, `LAND_COMBAT_ORG_DICE_SIZE = 4`,
  `LAND_COMBAT_ORG_DAMAGE_MODIFIER = 0.053`, `COMBAT_MINIMUM_TIME = 4`).
- Oracle instrument: console command `combat_analyzer <TAG1> <TAG2> <OOB1> <OOB2> [runs] [days]`
  (`documentation/console_commands_documentation.md`). Observed (O2, revision `8873ec77`, 2026-11-22):
  - it runs in the release build and declares war TAG1 → TAG2 itself (`game.log`);
  - the console prints each reply **above** the echoed command;
  - the reply is `<TAG1> Wins: N, <TAG2> Wins: N` / `<TAG> took N org damage, N manpower losses, N equipment lost`
    for each side / `Days: N Hours: N`, sides in the order of the arguments; the numbers are means over the runs;
    only means are printed, no spread;
  - it refuses, with "Failed to start combat, are the oob units not next to eachother?", OOBs in one province and
    OOBs in two neighbouring provinces of a neutral country (Australia). It works with each OOB in its own
    country's territory on their common border.
- Oracle O2 (vanilla plus the oracle mod, 1936.1.1, `disable_weather`): one division of 6 infantry
  (`CF_ORACLE_INF6_A`, province 1891 Sokoto, plains) against the same template (`CF_ORACLE_INF6_B`, province 2056
  Niamey, plains), no river, no forts, both full strength, no experience:

  | Command | Runs | Wins TAG1 / TAG2 | TAG1 org dmg | TAG1 manpower | TAG1 equipment | TAG2 org dmg | TAG2 manpower | TAG2 equipment | Duration |
  |---|---|---|---|---|---|---|---|---|---|
  | `ENG FRA A B` | 1 | 0 / 1 | 59.1268 | 1117 | 112 | 19.928 | 384 | 39 | 29 d 17 h |
  | `ENG FRA A B 10` | 10 | 0 / 10 | 59.12706 | 1124 | 112.5 | 20.38804 | 383 | 38.3 | 26 d 21 h |
  | `ENG FRA A B 100` | 100 | 0 / 100 | 59.09025 | 1120 | 112.04 | 20.72376 | 392 | 39.23 | 27 d 12 h |
  | `FRA ENG B A 100` | 100 | 0 / 100 | 59.10573 | 1121 | 112.2 | 20.87492 | 394 | 39.4 | 27 d 5 h |

  Read from it:
  - **TAG1 attacks (with OOB1), TAG2 defends.** Swapping the countries gives the same numbers, so the TAG1 side is
    the attacker, and ENG and FRA modifiers at game start make no visible difference here.
  - **The defender wins every run** between equal infantry divisions on plains.
  - **The attacker loses about 59.1 of its 60 organisation**: the battle ends when the attacker's organisation is
    almost gone (exact threshold unknown).
  - **A battle lasts about 27.5 days (≈ 660 hours)**; the defender loses about 20.7 organisation.
  - **Equipment lost = manpower lost × 0.1** on both sides (112.04 / 1120, 39.23 / 392), the same ratio as the
    template's 600 infantry equipment to 6000 manpower: losses are a share of the division, and no 0.7 factor
    (`EQUIPMENT_COMBAT_LOSS_FACTOR`) shows in this number.
- Oracle O2b (same setup, 2026-11-22): five batches of 100 runs and one of 1000.

  | Batch | Attacker org | Attacker manpower | Attacker equipment | Defender org | Defender manpower | Defender equipment | Duration |
  |---|---|---|---|---|---|---|---|
  | 100 #1 | 59.1 | 1120 | 112 | 20.71163 | 396 | 39.64 | 27 d 14 h |
  | 100 #2 | 59.09335 | 1121 | 112.16 | 20.80599 | 394 | 39.43 | 27 d 17 h |
  | 100 #3 | 59.10819 | 1120 | 112.06 | 20.34214 | 390 | 39.05 | 27 d 14 h |
  | 100 #4 | 59.09751 | 1118 | 111.9 | 20.63602 | 393 | 39.27 | 27 d 11 h |
  | 100 #5 | 59.11203 | 1118 | 111.85 | 20.74186 | 395 | 39.56 | 27 d 14 h |
  | 1000 | 59.09679 | 1123 | 112.369 | 20.78852 | 394 | 39.44 | 27 d 14 h |

  The defender won every run. The spread of the five 100-run means, times √100, estimates the spread of one
  battle: duration about 21 h, attacker organisation lost about 0.08, defender organisation lost about 1.8,
  attacker manpower about 13, defender manpower about 23 (five batches only, so these are rough, ±35%). The
  attacker's leftover organisation (60 − 59.10 = 0.90) barely varies between battles.
- **Tolerance** (our choice): a result agrees when our 1000-run mean is within 3 combined standard errors of the
  original's 1000-run mean, the original's standard error taken from the O2b spread (duration: 3 × √(0.67² + ours²)
  hours, about ±4 h).
- Ours: `sim::land_combat::battle`, one division against one, hourly, with the wiki rules above and the defines of
  `NDefines.NMilitary` (`CombatRules::from_defines`): attacks `random_round((soft × (1 − hardness) + hard ×
  hardness) × output / 10)`, where output is own strength rounded down to tenths; defenses `random_round(defense /
  10)` for the defender and `random_round(breakthrough / 10)` for the attacker; hit chance 10% while defenses are
  left, 40% after; per hit `1d2 × 0.06` strength and `1d4 × 0.053` organisation, times the piercing factor; night
  `× (1 − 0.5)` on attacks; at least `COMBAT_MINIMUM_TIME` hours.
- **Guesses** (`sim::land_combat::Guesses`): night is 19:00–6:00 and the battle starts at 13:00; a side stops at
  zero organisation or strength; both sides fire on the state at the start of the hour; if both stop in the same
  hour the attack fails; a shooter whose armor exceeds the target's piercing uses the `*_ARMOR_ON_SOFT_DICE_SIZE`
  dice instead of the normal ones; manpower lost = share of strength lost × manpower.
- Comparison with O2 (`crates/sim/tests/land_combat.rs`, 1000 runs each, 2026-11-22):

  | | Original (100 runs) | Ours, no night | Ours, night 19:00–6:00 |
  |---|---|---|---|
  | Attacker wins | 0% | 0% | 0% |
  | Duration | 660 h | 611 h | 997 h |
  | Attacker organisation lost | 59.09 | 60.00 | 60.00 |
  | Attacker manpower lost | 1120 | 1636 | 1634 |
  | Defender organisation lost | 20.72 | 23.54 | 28.71 |
  | Defender manpower lost | 392 | 640 | 781 |

- Comparison with O2/O2b (`crates/sim/tests/land_combat.rs`, 1000 runs each, 2026-11-22):

  | | Original (1000 runs) | Ours, no night | Ours, night 19:00–6:00 |
  |---|---|---|---|
  | Attacker wins | 0% | 0% | 0% |
  | Duration | 662 h | 611 h | 997 h |
  | Duration, one battle's deviation | ≈ 21 h | 33 h | 56 h |
  | Attacker organisation lost | 59.10 | 60.00 | 60.00 |
  | Attacker manpower lost | 1123 | 1636 | 1634 |
  | Defender organisation lost | 20.79 | 23.54 | 28.71 |
  | Defender organisation, one battle's deviation | ≈ 1.8 | 2.4 | 2.8 |
  | Defender manpower lost | 394 | 640 | 781 |

  **Does not agree** (the duration is 51 h off against a tolerance of about 4 h). What it shows: the night guess as
  written is wrong (too slow); without night the duration is 8% short and the defender loses 13% too much
  organisation; our battles vary more than the original's (33 h against 21 h), so the original has less randomness
  somewhere; our manpower losses are about 1/0.7 of the original's for the attacker (1636 × 0.7 = 1145 against
  1123), a hint that `EQUIPMENT_COMBAT_LOSS_FACTOR = 0.7` or a similar factor applies to reported losses (not
  checked); the original's attacker stops with 0.90 organisation left, almost always the same, ours at zero. These
  are not tuned.
- Oracle O2c (2026-11-22): `combat_analyzer` with a day limit (`... 1000 1`, `... 1000 2`, `... 1000 5`,
  `... 1000 10`, and later `... 1 1` with the game running for one in-game day) printed **nothing**, not even the
  echo of the command, and `game.log` shows only the war declaration. The day limit is unusable as an instrument.
  Instead, scenario O2d varies the size of both divisions (1, 2, 3 and 6 infantry battalions): the number of attacks
  and defenses per hour changes, which separates rounding rules, night and the stopping rule. Our predictions for
  each size are printed by `crates/sim/tests/land_combat.rs` (no night: INF3 ≈ 1365 h, INF2 ≈ 2120 h, INF1 ≈ 1797 h
  with the one-battalion attacker destroyed by strength loss before its organisation runs out).
- Oracle O2d (2026-11-22, played as ENG, `disable_weather`, 1000 runs each; the defender won every run):

  | Size | Attacker org | Attacker manpower | Attacker equipment | Defender org | Defender manpower | Defender equipment | Duration |
  |---|---|---|---|---|---|---|---|
  | INF6 (O2b) | 59.09679 | 1123 | 112.369 | 20.78852 | 394 | 39.44 | 27 d 14 h = 662 h |
  | INF3 | 59.07396 | 1122 | 112.26 | 15.25124 | 290 | 29.002 | 48 d 6 h = 1158 h |
  | INF2 | 59.07351 | 1122 | 112.295 | 10.81208 | 205 | 20.573 | 63 d 15 h = 1527 h |

  Read from it:
  - **The attacker always loses the same absolute amount**: about 59.07 organisation and 1122 manpower (= 28.05
    HP at 25 HP per 1000 manpower), whatever the division size (37% of INF3, 56% of INF2). Organisation and strength
    fall together hit by hit, so the attacker absorbs the same number of hits before it stops.
  - **Reported losses are 0.7 of the strength damage**: per hit the expected damage is `2.5 × 0.053 = 0.1325`
    organisation and `1.5 × 0.06 = 0.09` strength, ratio 1.472; the observed ratio is 59.07 / 28.05 = 2.106 =
    1.472 / 0.70. Equipment lost is the same share. This matches `EQUIPMENT_COMBAT_LOSS_FACTOR = 0.70`; whether the
    factor applies to the reported numbers only or to the strength actually lost is not known yet.
  - Hits on the attacker per hour (0.1325 organisation per hit): INF6 0.673, INF3 0.385, INF2 0.292.
  - Ours (no night): INF6 611 h, INF3 1365 h, INF2 2120 h. The original's battles shorten less with size than ours:
    small divisions hit relatively more often in the original. Candidate causes (rounding, the strength output steps,
    night) are to be tested as variants against all sizes together, not fitted one at a time.
- Oracle O2d, INF1 (2026-11-22, new game, alone, 1000 runs): attacker org 40.06947, manpower 741, equipment 74.12;
  defender org 7.57463, manpower 143, equipment 14.375; 83 d 20 h = 2012 h; the defender "won" every run.
  - **741 of 1000 manpower is more than 0.7 × 1000**, so the 0.7 factor is not only on the report: the strength
    actually lost per hit is `0.7 × 1d2 × 0.06`. Since this run, `sim::land_combat` applies
    `EQUIPMENT_COMBAT_LOSS_FACTOR` to the strength damage (`CombatRules::strength_loss`; that this define is the
    cause is a guess, its value and comment fit).
  - **Guess: `combat_analyzer` stops a battle after 84 days (2016 h).** The INF1 attacker still had about 20
    organisation and 26% strength, yet every run ended at 2012 h on average, just under 84 days. Our INF1 battles cut
    at 2016 h give, without night, attacker org 41.89 / manpower 797 and defender org 8.62 / manpower 164 (original
    40.07 / 741 and 7.57 / 143); with night 19:00–6:00, 32.08 / 610 and 7.62 / 145.
- Comparison after the strength-loss change (1000 runs each, no night; the night 19:00–6:00 variant is slower for
  every size: 952, 2049, 2694 h):

  | Size | Duration, original | Duration, ours | Defender org, original | Defender org, ours | Attacker manpower, original | Attacker manpower, ours |
  |---|---|---|---|---|---|---|
  | INF6 | 662 h | 600 h | 20.79 | 24.39 | 1123 | 1145 |
  | INF3 | 1158 h | 1290 h | 15.25 | 22.96 | 1122 | 1146 |
  | INF2 | 1527 h | 2001 h | 10.81 | 20.71 | 1122 | 1143 |
  | INF1 (cut at 84 d) | 2012 h | 2016 h | 7.57 | 8.62 | 741 | 797 |

  The attacker's losses now agree within 2–8%. The durations do not: ours are too short for INF6 and too long for
  INF3 and INF2, and our defender loses far too much organisation in the smaller sizes. No single night length fixes
  all sizes, so the next step is to test variants of the rules (how attacks and defenses are rounded, how strength
  scales the output, night length, when a side stops) against all four sizes at once.
- Variant sweep (2026-11-22, no new game data; `crates/sim/tests/land_combat_variants.rs`, ignored by default, run
  with `cargo test -p sim --release --test land_combat_variants -- --ignored --nocapture`). Each variant changes
  `sim::land_combat::Guesses` and runs 1000 battles per size; score = sum over the four sizes of the squared
  relative errors of duration (INF1: attacker organisation, since its battles are cut) and defender organisation.
  Two factors the wiki lists but the model lacked were tried: **experience** (oracle divisions have
  `start_experience_factor = 0`; `UNIT_EXP_LEVELS = { 0.1, ... }`, `EXPERIENCE_COMBAT_FACTOR = 0.25`; the wiki gives
  −25% for green) and **combat tactics** (`common/combat_tactics.txt`, re-picked every `TACTIC_SWAP_FREQUENCEY = 12`
  h; without generals the attacker has Attack, +5% attacker damage, or Shock, −25% defender damage, weight 4 each,
  and the defender Defend, +5% defender damage; averaged as ×1.025 / ×0.925, a guess). Results (error of duration
  INF6 / INF3 / INF2, of defender organisation INF6 / INF3 / INF2 / INF1):

  | Variant | Score | Duration | Defender org |
  |---|---|---|---|
  | A wiki rules, no night | 1.26 | −9% / +11% / +31% | +17% / +51% / +92% / +14% |
  | B wiki rules, night 19:00–6:00 | 3.06 | +44% / +77% / +76% | +40% / +79% / +93% / +1% |
  | C A, 6 night hours | 1.71 | +11% / +37% / +50% | +26% / +62% / +92% / +9% |
  | D A, attacks not scaled by strength | 3.19 | −24% / −13% / −1% | +16% / +57% / +122% / +111% |
  | E A, attacks scaled linearly by strength | 1.08 | −19% / −1% / +19% | +11% / +43% / +87% / +19% |
  | F A, expected values, no rounding or dice | 1.50 | −10% / +11% / +33% | +17% / +51% / +94% / +38% |
  | G A, green −25% | 1.20 | +21% / +49% / +47% | +18% / +51% / +62% / −3% |
  | I A, green and tactics | 2.13 | +31% / +63% / +60% | +30% / +70% / +81% / +3% |
  | K I, defenses scaled by strength steps | 0.82 | +18% / +34% / +36% | +18% / +42% / +56% / 0% |
  | M I, damage per hit × shooter's strength steps ÷ target's strength | 0.74 | +31% / +45% / +27% | +17% / +28% / +17% / −35% |
  | P fitted: M without rounding, damage ×1.1 attacker / ×1.2 defender | 0.06 | +1% / +4% / +11% | −4% / −1% / +8% / −20% |

  **No variant agrees** within the tolerance (about ±4 h on duration); even the fitted one is 165 h off on INF2 and
  20% off on INF1, and its two damage factors are free parameters fitted to these numbers, not rules. Read from
  the sweep:
  - The wiki's random rounding is not the cause: replacing it by expected values (F) barely changes INF6–INF2.
  - Night in any length makes every size worse, consistently with O2 (the original is faster than our 19:00–6:00
    night). Whether `combat_analyzer` has night at all is unknown.
  - Experience −25% and the tactics average, both documented, make the durations worse on their own; they could
    still be real and offset by a factor we lack.
  - The shape of the error is the same in every variant: in the original, as the attacker loses strength its own
    damage falls faster than linearly (about as its strength squared, from the defender's organisation losses),
    while the damage it takes grows (about as 1 / its strength, from the attacker's losses per hour: 0.0199,
    0.0193, 0.0170, 0.0149 organisation per hour per battalion for INF1, INF2, INF3, INF6). Small divisions lose
    a larger share of strength, which is why they "hit relatively more" in O2d. No documented rule gives this.
  - Open hypotheses for the next oracle runs (need game data): a battle between divisions of **different** sizes
    (INF6 attacking INF2 and INF2 attacking INF6) separates "depends on the shooter's strength" from "depends on the
    target's strength"; a battle with one side at reduced starting strength (`start_equipment_factor = 0.5`) shows
    directly how strength changes output and damage taken; and the battle screen at a known hour shows whether
    night and which tactics apply in `combat_analyzer`.
- Oracle O2e, O2f (2026-11-22 setup, run 2026-11-29; vanilla plus the oracle mod, played as ENG, `disable_weather`,
  1000 runs each). `INF6H` is INF6 with `start_equipment_factor = 0.5`. "org/h" is the organisation damage a side
  **takes** per hour of battle (mean damage / mean duration):

  | Attacker vs defender | Winner | Duration | Attacker org / mp / eq lost | Defender org / mp / eq lost |
  |---|---|---|---|---|
  | INF6 vs INF2 | attacker 1000 | 70 d 9 h = 1689 h | 16.48644 / 313 / 31.372 | 59.09035 / 1124 / 112.428 |
  | INF2 vs INF6 | defender 1000 | 19 d 21 h = 477 h | 59.11315 / 1126 / 112.641 | 3.46763 / 65 / 6.569 |
  | INF6H vs INF6 | defender 1000 | 21 d 19 h = 523 h | 59.11238 / 1123 / 56.161 | 8.21033 / 156 / 15.623 |
  | INF6 vs INF6H | attacker 998, defender 2 | 77 d 4 h = 1852 h | 48.70331 / 927 / 92.742 | 59.07077 / 1124 / 56.248 |

  Organisation damage per hour, taken by attacker | defender: INF6–INF6 0.0893 | 0.0314; INF3–INF3 0.0510 | 0.0132;
  INF2–INF2 0.0387 | 0.0071; INF1–INF1 0.0199 | 0.0038; INF6–INF2 0.0098 | 0.0350; INF2–INF6 0.1239 | 0.0073;
  INF6H–INF6 0.1130 | 0.0157; INF6–INF6H 0.0263 | 0.0319. Read from these (verified unless marked):
  - **Manpower lost = 19.0 × organisation lost**, for both sides in all eight battles (18.7–19.05; INF1's attacker
    18.5), whatever the sizes and the starting equipment. The wiki's dice give exactly this: mean strength per hit
    1.5 × 0.06 × `EQUIPMENT_COMBAT_LOSS_FACTOR` 0.7 × 40 manpower per HP, over mean organisation per hit
    2.5 × 0.053, = 19.02. So every hit deals both, in the documented ratio, and organisation damage is **not**
    divided by the target's number of battalions.
  - **Equipment lost = manpower lost × 0.1** at full equipment and **× 0.05** at half (INF6H): equipment loss
    follows the share of equipment the division has.
  - **Damage taken does not depend on the target's size or strength when every attack is blocked:** the INF6
    attacker (soft attack about 31 against the defender's defense of 99 or 33) deals 0.0314 to INF6, 0.0350 to
    INF2, 0.0319 to INF6H; the INF2 attacker deals 0.0071 to INF2 and 0.0073 to INF6. This **rules out** the
    variants "damage per hit / target strength" (M, N, O, P of the sweep).
  - **The shooter's output follows its strength about linearly:** INF6H attacking deals 0.0157, half of INF6's
    0.0314.
  - **A weaker target takes more from the defender**, through its breakthrough: the INF6 defender deals 0.0893 to
    INF6, 0.1130 to INF6H, 0.1239 to INF2. Hypothesis: the target's defense and breakthrough also scale with
    strength (half breakthrough lets more of the defender's attacks through).
  - Still unexplained: the attacker's output against a fully blocked target, compared with the wiki's
    "attack / 10 attacks per hour, 10% hit when blocked" and the tactics observed in O2g, is 0.82 (INF6), 0.69
    (INF3), 0.56 (INF2) and 0.59 (INF1) of the prediction; it falls with size. Not tested yet as a variant.
- Oracle O2g (2026-11-29): `combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF6_B 1 30` puts a live battle on the
  Sokoto/Niamey border (started 1936.1.1 12:00). The battle window and its tooltips showed:
  - Soft attack of each side as "base 36.0, changed by X% because: experience −25.00%, damage from the tactic +N%".
    Experience and tactics **multiply**: 36 × 0.75 × 1.15 = 31.05 (shown 31.0, X = 86.25%), 36 × 0.75 × 1.05 = 28.35
    (28.3, 78.75%), 36 × 0.75 = 27.0 (75.00%), 36 × 0.75 × 0.80 = 21.6 (60.00%). **Verified**: oracle divisions with
    `start_experience_factor = 0` are green, −25% on attack (and on the shown defense 99 = 132 × 0.75 and
    breakthrough 13).
  - Tactics, from the localisation (`localisation/russian`): at 12:00 and 14:00 the attacker had
    `tactic_planned_attack` (`attacker = 0.15`; marked `active = no` in `common/combat_tactics.txt`, so ENG must
    have it from a technology or doctrine) and the defender `tactic_basic_defend` (`defender = 0.05`). At 2:00 of
    the next day the attacker had `tactic_shock` (`defender = -0.25`) and the defender `tactic_basic_defend`: the
    defender's attack showed −20% = −0.25 + 0.05. **Verified**: the modifiers of both sides' tactics that apply to
    one side **add**, and the sum multiplies the attack value itself (not the damage per hit). The pick changed
    between 14:00 and 2:00 (every 12 hours, `TACTIC_SWAP_FREQUENCEY`; exact hour unmeasured).
  - **Night:** at 2:00 the map was dark around Niamey, but no night line appeared in either attack tooltip and the
    attack values had no night factor (27.0 and 21.6 are fully explained above). **Observation:** the documented
    night penalty (`BASE_NIGHT_ATTACK_PENALTY = -0.5`) is not shown in the attack value; together with the sweep
    (any night makes every size worse) the working assumption becomes **no night penalty for these divisions**.
    Guess until a battle tooltip ever shows one (it may apply only to a stat these divisions lack).
  - The window showed combat width 70 and "12" on each side (meaning not identified).
- Model after O2e–O2g (2026-11-29, `crates/sim/tests/land_combat_variants.rs`, 1000 runs per battle, all eight
  battles). `sim::land_combat` now takes a starting equipment share per side (`Setup`, strength damage removes
  equipment in proportion, as O2f showed), picks tactics by weight every `TACTIC_SWAP_FREQUENCEY` hours from lists
  the caller gives (here, from the triggers and the `grand_battleplan` doctrine of ENG and FRA: attacker
  `tactic_basic_attack`, `tactic_shock`, `tactic_planned_attack`; defender `tactic_basic_defend`; counters not
  modelled), applies tactics and experience to the attack value as O2g showed, and lets the attacker's attacks, the
  defender's attacks, the breakthrough and the defense each follow strength in its own way: not at all, equipment
  share `e`, `e` in tenths (the wiki's rule), or manpower share × equipment share `m·e`. 55 variants (experience
  −25%, observed tactics, no night) against the wiki's rules (score 1.72, sum of squared relative errors):

  | Variant | Score | 6-6 | 3-3 | 2-2 | 1-1 | 6-2 | 2-6 | 6H-6 | 6-6H |
  |---|---|---|---|---|---|---|---|---|---|
  | attacks `m·e`, defender attacks `e`, breakthrough `m·e`, defense not scaled | 0.196 | +2% +2% | +11% +8% | +14% +13% | −1% −25% | −2% −18% | −1% −6% | +1% 0% | −2% −21% |
  | attacks `e` in tenths (wiki), the rest as above | 0.325 | +2% +6% | +11% +23% | +15% +38% | −3% −3% | +4% −12% | −1% +15% | +1% −3% | −3% −21% |
  | attacks `m·e`, breakthrough `e` | 0.327 | +7% +7% | +21% +17% | +23% +20% | −5% −24% | −2% −18% | +1% −4% | +3% +2% | −3% −23% |

  (per battle: duration, or attacker organisation for the capped INF1; then the organisation loss of the side that
  did not break). **No variant agrees within tolerance**; the best is far closer than the wiki's rules. Read from the
  sweep:
  - Scaling the defender's **defense** with strength is always worse (6-2: the small defender then collapses in
    1127 h against the original's 1689 h): **guess, strongly supported:** defense does not follow strength.
  - The attacker's **breakthrough** following strength (`m·e` or `e`) is needed for the half-equipment attacker
    (6H-6) and helps every battle.
  - The best fit wants the attacker's output to fall as `m·e` (about strength squared in battle; exactly half at half
    equipment, as O2f showed) but the defender's only as `e`. That asymmetry has no documented reason and is
    probably standing in for a rule we do not have; the remaining errors are the medium sizes lasting too long
    (3-3 +11%, 2-2 +14%) and the weak or small defender dealing too little (6-2 −18%, 6-6H −21%, 1-1 −25%).
  - Defaults of `Guesses` stay the wiki's rules until a variant agrees.
- Experience gained in battle (2026-11-29, same sweep, `Guesses::experience_gain`). The defines give
  `UNIT_EXPERIENCE_PER_COMBAT_HOUR = 0.0001`, `UNIT_EXP_LEVELS = { 0.1, 0.3, 0.75, 0.9 }` and
  `EXPERIENCE_COMBAT_FACTOR = 0.25`; the wiki ("Experience", read 2026-11-29) gives land divisions whole levels:
  green −25%, trained (10%) 0, regular (30%) +25%, seasoned (75%) +50%, veterans (90%) +75%. If combat hours add
  experience at that rate, a green division becomes trained after about 1000 hours, and **every battle the model gets
  badly wrong lasts longer than that** (3-3, 2-2, 1-1, 6-2, 6-6H), while the short ones agree. Results (best
  scaling as above: attacks `m·e`, defender attacks `e`, breakthrough `m·e`):

  | Experience rule | Score | 6-6 | 3-3 | 2-2 | 1-1 | 6-2 | 2-6 | 6H-6 | 6-6H |
  |---|---|---|---|---|---|---|---|---|---|
  | constant −25% (before) | 0.196 | +2% +2% | +11% +8% | +14% +13% | −1% −25% | −2% −18% | −1% −6% | +1% 0% | −2% −21% |
  | both sides gain 0.0001 per hour | 0.201 | +2% +2% | +5% +8% | +3% +14% | +15% −24% | −12% −18% | −1% −6% | +1% 0% | −13% −15% |
  | gain, strength lost takes experience with it | 0.280 | +2% +2% | +5% +4% | +2% +7% | +16% −29% | −19% −29% | −1% −6% | +1% 0% | −13% −16% |
  | gain × enemy strength / own strength | 0.180 | +2% +2% | +11% +15% | +8% +20% | +9% −20% | −1% +17% | −1% +2% | +1% 0% | −11% −11% |

  - The equal gain fixes the medium battles' durations (3-3 +11% → +5%, 2-2 +14% → +3%) but makes the long battles
    won by the stronger attacker too short (6-2, 6-6H). **None agrees within tolerance**; experience gain remains a
    **hypothesis** that fits the shape of the errors. Defaults unchanged (off). ENG and FRA start with no unit
    experience gain modifier (`experience_gain_army_unit_factor` appears only in ideas, traits, focuses and the
    AI-difficulty modifier `diff_strong_ai_generic`).
  - **Oracle O2h (2026-11-29), verified:** divisions **do** gain experience in battle. In a live INF2–INF2 battle
    (started 1 Jan 12:00) both sides showed "experience −25%" at 481 hours and no experience line at 732 hours (the
    attack then exactly base × tactic, so "trained" is a factor of 1.0, as the wiki says). The change came **sooner
    than** `UNIT_EXPERIENCE_PER_COMBAT_HOUR` alone gives (1000 h): the gain is 1.37–2.08 × 0.0001 per hour, cause
    unknown. Sweep with faster gain (both sides alike, same scaling as above): ×1.4 scores 0.235 and fixes the equal
    battles (3-3 −1% +9%, 2-2 −1% +15%, 6-6 +2% +2%) but not the unequal ones (6-2 −16% −18%, 6-6H −17% −15%) or
    1-1 (+19% −23%); ×1.5, ×1.7, ×2 are worse, and "× enemy / own strength" overshoots 6-2.
  - **Oracle O2h, second run (2026-11-29), verified:** the experience line disappeared from **both** sides at the
    same moment, between 18:00 and 20:00 on 28 January, i.e. after 654–656 hours of battle. So in this battle the
    gain is 0.1 / 655 ≈ **1.53 × `UNIT_EXPERIENCE_PER_COMBAT_HOUR`** per hour for each side; what the extra 0.53
    comes from is unknown (guess: a factor we have not found; the rate is used as measured). Both sides gain alike
    although the defender deals about 5 times the organisation damage the attacker deals (0.0387 against 0.0071 per
    hour, O2d), so **relative damage does not change unit experience**: `MAX_RELATIVE_COMBAT_DAMAGE_TO_MODIFY_XP`,
    `XP_GAIN_FACTOR_FOR_MAX_RELATIVE_COMBAT_DAMAGE` and `XP_DECAY_RATE_PER_HOUR_IN_COMBAT` (whose comment says "you
    gain more XP if you are doing more damage relative to enemy") must apply to other experience (country or
    commanders).
  - **Oracle O2h2 (2026-11-29), verified:** INF6 attacking INF2 (live battle from 1 Jan 12:00): the line
    disappeared from both sides at the same moment, **exactly 19:00 on 28 January**, the 655th hour (the INF2–INF2
    run agrees: between 18:00 and 20:00). So **division size does not change the gain** (`DIVISION_SIZE_FOR_XP`
    must be for other experience), and the gain is the same for both sides whatever their size and damage. Hour 655
    and not 654 puts the gain in (0.1 / 655, 0.1 / 654] = 1.5267–1.5291 × 0.0001 per hour; the model uses
    **1.528** (`experience_rate`, a measured number whose cause is unknown) and keeps experience as hours of battle,
    because 0.0001 × 1.528 is finer than `Fixed` resolves (a unit test pins hour 655). The French AI assigns a
    commander to its division almost at once in live battles ("commander skill +13.75%" on its attack); in the
    1000-run `combat_analyzer` mode that cannot matter much, since swapping the countries gave the same numbers (O2).
  - Sweep with the measured rate (`experience_rate = 1.528`, all scalings of attacks and breakthrough): the best is
    again attacks `m·e`, defender attacks `e`, breakthrough `m·e`, score 0.248: 6-6 +1% +2%, 3-3 −3% +9%, 2-2 −2%
    +15%, 1-1 +21% −24%, 6-2 −17% −18%, 2-6 −1% −6%, 6H-6 +1% 0%, 6-6H −18% −14%. The equal battles now agree in
    duration; what is left is the unequal ones (a strong attacker beats a weak defender too fast, and the weak
    defender deals too little) and the capped 1-1 (where the 84-day cap is itself a guess).
- Unequal battles (2026-11-29, no new game data; `crates/sim/tests/land_combat_variants.rs`, variants "strict" and
  "xp applies"). With the measured experience rate, the best model gives the strong attacker against the weak
  defender (6-2, 6-6H) a battle 17–18% too short. Per hour, the weak defender's damage agrees (6-2: ours 0.0096
  organisation per hour, original 0.0098); what is too high is the **attacker's** damage, and only after both sides
  become trained at hour 655 (before it, 6-2 gave −2% without experience gain). The equal battles show the same
  after hour 655: the attacker deals too much (3-3 +9%, 2-2 +15% organisation lost by the defender).
  - **The wiki taken literally is refuted.** "Land battle" (read again 2026-11-29) says that damage to HP "does not
    change the other stats of the unit before the combat is finished" and that the damage output is scaled by
    strength in steps of 10% (its example applies the 90% to the damage per hit). As variants: attacks, defense and
    breakthrough fixed at the starting equipment share (`Scaling::Initial`) and the damage per hit times strength
    in tenths (`Scaling::StrengthSteps`), with or without experience gain: score 1.55–1.82, against 0.248 for the
    best model (equal battles 12–57% too long).
  - **Where experience acts** (16 variants: each subset of the attacker's attacks A, its breakthrough B, the
    defender's attacks D, its defense F; the scaling as before, experience rate 1.528). Best, score 0.1655:
    experience changes **B and D but not A** (F makes no difference, every attack in these battles is blocked
    anyway): 6-6 +1% +1%, 3-3 −3% −2%, 2-2 −3% +2%, 1-1 +22% −32%, 6-2 −2% −4%, 2-6 −1% −6%, 6H-6 +1% 0%, 6-6H 0%
    +8%. All four (the previous model) score 0.2475; without A the unequal battles agree to within a few per cent.
    Only the capped 1-1 stays far off, where the 84-day cap is itself a guess.
  - **This contradicts an observation and is not adopted.** O2h showed the attacker's attack value rise when the
    "experience −25%" line went away. Either the shown value is not what decides the number of hits, or something
    else offsets it (for example the defender's experience protecting it, which would act the same way while both
    sides train together). In every battle so far both sides were green and trained at the same hour, so the data
    cannot separate these. Oracle O2i (trained INF6 against green INF6, both ways, `oracle/README.md`) does:
    predictions in `crates/sim/tests/land_combat_o2i.rs` (trained attacker: the defender loses ≈ 34.8 organisation
    if experience raises the attacker's attacks, ≈ 24.7 if not). `Guesses::experience_applies` defaults to all
    four; `Setup` now takes each side's starting experience.
  - **Oracle O2i (2026-11-30), verified:** `CF_ORACLE_INF6T_A/B` (INF6 with `start_experience_factor = 0.2`)
    against green INF6, ENG attacking, 1000 runs each. In the live battle the trained INF6T attacker's soft attack
    showed "base 36.0, changed by 100.00%" with no experience line (so 0.2 is "trained", factor 1.0, as
    `UNIT_EXP_LEVELS` gives), the green defender's "36 × 60%: experience −25%, damage from defensive tactic −20%"
    (21.6; the attacker had picked Shock, as in O2g).

    | Battle | Duration | Attacker org lost / mp / eq | Defender org lost / mp / eq |
    |---|---|---|---|
    | INF6T attacks INF6 | 41 d 4 h = 988 h | 59.07306 / 1122 / 112.248 | 41.18713 / 783 / 78.35 |
    | INF6 attacks INF6T | 18 d 19 h = 451 h | 59.12186 / 1125 / 112.571 | 14.16892 / 269 / 26.955 |

    Against green–green INF6 (662 h, defender 20.79): a trained attacker deals **1.33 ×** the organisation damage
    per hour (0.0417 against 0.0314 = 1 / 0.75: its attacks are all blocked, so damage follows the attack value) and
    takes only **0.67 ×** (0.0598 against 0.0893). A trained defender takes the same damage per hour as a green one
    (0.0314) and deals 1.47 ×. So **experience does raise the attacker's attacks**, as the O2h tooltip showed: the
    prediction without it (24.7) is refuted, `.BD.` was a coincidental fit. Mp lost is again 19.0 × org lost.
  - Sweep of where experience acts, now on all ten battles (`land_combat_variants.rs`, `VARIANTS="xp applies"`):
    **all four (ABDF, the default) is best**, score 0.310; `.BD.` 0.371. The trained defender (6-6T: 443 h, −2%
    −2%) agrees. The trained attacker does not: ours 795 h and 34.8 (−20%, −15%); it dies too soon, i.e. the green
    defender's damage to a trained attacker is too high in our model (ours 0.0755 per hour, original 0.0598). Still
    open, with the unequal 6-2 and 6-6H (−17%) and the capped 1-1. Defaults unchanged.
- **Where the remaining error comes from** (2026-11-30, no new game data; a mean-field copy of the model in Python,
  checked against the Rust sweep to about 1%, then `land_combat_variants.rs`, `VARIANTS="xp applies"`). Per hour, the
  green defender of 6T-6 deals the trained attacker 0.0755 organisation in our model and 0.0598 in the original. The
  attacker's own damage agrees (ours 0.0427 per hour against 0.0417), so the error is only in what the trained
  attacker **takes**. A naive count (defender attacks 36 × 0.75 × tactics / 10 ≈ 2.6, attacker's defenses 18 / 10 =
  1.8, 10% and 40% hit chances) already gives about 0.067 per hour before the defender becomes trained at hour 655,
  so the excess is not caused by the strength scaling or by the defender's gained experience.
  - `experience_applies` now means: a value left out follows the experience the division **started** with, not
    "green" (unit test `starting_experience_and_where_it_applies`). With this meaning, experience gained in the
    battle not raising the attacker's attacks (`.BDF`) and the attacker's breakthrough following its equipment share
    `e` (not `m·e`) score **0.1825**, the best so far: 6-6 +5% +5%, 3-3 +5% +5%, 2-2 +6% +9%, 1-1 +17% −30%, **6-2 −2%
    −4%**, 2-6 +1% −4%, 6H-6 +3% +2%, **6-6H 0% −2%**, **6T-6 −14% −13%**, 6-6T +1% +1%. So the unequal battles' error
    (−17%) is the attacker's damage rising when it becomes trained at hour 655; the starting experience of O2i does
    raise it. **Hypothesis**, not adopted (defaults unchanged): the O2h tooltip showed the gained level on the attack
    value, and "the defender's gained experience protects it" fits the same ten battles equally well.
  - The 6T-6 error has a **different cause**: the trained attacker needs about 0.8 × the damage it takes, or about
    1.25 × its breakthrough (as if it were one level higher for its defenses only). No source or define gives either;
    interpolating experience between levels (as the wiki says air units do) for breakthrough helps 6T-6 (−3%) but
    makes the equal battles 10–13% too long. Experience as a ratio of the two sides' levels, or reducing damage taken,
    is worse overall. **Open**; oracle O2j (`oracle/README.md`) reads the trained attacker's breakthrough tooltip and
    separates the two rules of the point above.
  - The capped 1-1 is off in a third way (the attacker deals 25–30% too little in every variant): its attacker loses
    74% of its strength, so `m·e` scaling of its attacks probably falls too fast there; `e` would fit it but not the
    medium sizes. Open.
- **Oracle O2j (2026-12-01), verified** (`oracle/README.md`; vanilla plus the oracle mod, ENG attacking, 1000 runs).
  Live INF6T–INF6 battle: the trained attacker's **breakthrough tooltip shows 18.0**, "changed by 100.00%", no other
  line (attack 37.8 = 36 × 1.05 with the Attack tactic); the green defender's attack 28.3 = 36 × 0.75 × 1.05 and
  defense 99.0 = 132 × 0.75. Both sides' experience lines changed at **exactly 19:00 on 28 January** (hour 655): the
  attacker (0.2) to "experience +25%" (regular), the defender lost "−25%" (trained), as the model gains them.

  | Battle | Winner | Duration | Attacker org / mp / eq lost | Defender org / mp / eq lost |
  |---|---|---|---|---|
  | INF6 attacks INF2R (`start_experience_factor = 0.3`) | attacker 1000 | 76 d 1 h = 1825 h | 36.69217 / 697 / 69.763 | 59.07865 / 1124 / 112.447 |
  | INF6R (0.3) attacks INF6 | attacker 827, defender 173 | 46 d 10 h = 1114 h | 54.80895 / 1041 / 104.156 | 58.69801 / 1115 / 111.599 |

  Read from it (mp lost is again 19.0 × org lost):
  - **Experience gained in the battle does not raise the attacker's damage** (verified as far as these rules go): the
    regular INF2R defender cannot change level, so neither "the defender's gained experience protects it" nor "it
    raises the attacker's attacks" applies to it, and both predicted ≈ 1488 h; the original took 1825 h, the
    prediction of "it does not" was ≈ 1780 h (−3%). The attacker's starting experience does raise them (O2i). Why the
    tooltip shows the gained level on the attack value (O2h) and the hits do not follow it is not known.
  - **The trained attacker's missing resistance is not in its breakthrough** as shown: 18.0, as modelled.
  - **Experienced divisions are stronger in the original than the shown ±25% per level gives**, both ways, and no
    rule tried fits: a regular or trained **attacker takes less** than the model gives (6T-6 −14% duration; 6R-6: the
    original's attacker wins 83% of the battles, ours about 6% and dies after 1008 h), and a regular **defender deals
    more** (6-2R: the attacker loses 36.7 organisation, ours 29.5, −20%). Tried without success (mean-field copy of the
    model, all twelve battles): experience on the number of attacks, on the defenses or on the damage per hit, as a
    ratio of the two sides' levels, on the damage taken, as an extra power of the level factor on damage dealt or
    taken, from the starting or the gained level. The best model stays `.BDF` with breakthrough `e`, score 0.2386 on
    twelve battles (`land_combat_variants.rs`); defaults unchanged. **Open.**
- **Baseline for the next steps** (2026-12-01): `Guesses::best_fit()` collects the best variant above (no night,
  green −25%, experience gained at 1.528 × the define and not raising the attacker's attacks, attacks `m·e`,
  defender attacks and breakthrough `e`). It is fitted, so it is not the default; terrain and the later factors are
  compared as changes against it.
- **Open leads for land combat** (2026-12-01; a summary of the entries above, so the work can be resumed later
  without rereading them all). Status: step 3 of the M4 plan is closed with a documented error; nothing below blocks
  other milestones. Everything was measured on game 1.20.0.0, revision `8873ec77`; if the game changes, re-measure
  before trusting the numbers.
  - **Where the model stands:** `Guesses::best_fit()`, score 0.2386 on twelve battles
    (`crates/sim/tests/land_combat_variants.rs`, `VARIANTS=<substring>` filters, release build, several minutes,
    `HOI4_DIR` must be set explicitly). Equal-size battles agree in duration. Defaults of `Guesses` are still the
    wiki's rules, not the fit.
  - **Not explained (each is a separate cause):**
    1. The capped 1-1 battle: the attacker deals 25–30% too little in every variant. `m·e` scaling of its attacks
       probably falls too fast for it; `e` fits it but not the medium sizes. The 84-day cap is itself a guess.
    2. A trained or regular **attacker takes less** than the model gives (6T-6 about −14% duration; 6R-6: the
       original's attacker wins 83% of the battles, ours about 6%).
    3. A regular **defender deals more** (6-2R: attacker loses 36.7 organisation, ours 29.5, −20%).
    4. Why the experience gain is 1.528 × `UNIT_EXPERIENCE_PER_COMBAT_HOUR` (measured at hour 655, used as is).
    5. Why the tooltip shows the gained experience level on the attack value (O2h) while the hits do not follow it
       (O2j).
    6. (O4, revision `0fd124c5`) Terrain lowers the attacker's breakthrough in the tooltip, yet the battle lasts as
       long as on plains (forest, hills) or longer (jungle +17 h); a small river shortens it by 7%, our model by
       19%. The attacker's breakthrough matters less for its losses in the original than in the model.
  - **Refuted, do not retry as they stand:** the wiki's literal rules (stats fixed at battle start, damage per hit
    times strength in tenths: score 1.55 and worse); `damage_taken_inverse` variants (damage taken does not depend on
    the target's size when blocked, O2efg); night factor (worsens all variants; none shown in the tooltip);
    "experience does not apply to the attacker's attacks" (`.BD.`, refuted by O2i); "the defender's gained
    experience protects it" and "gained experience raises the attacker's attacks" (both refuted by O2j); experience
    as a ratio of the two sides' levels, on the number of attacks, on defenses, on damage per hit, on damage taken,
    as an extra power of the level factor, or interpolated between levels.
  - **Ideas not tried yet** (guesses, not findings): a rule where a division's level of experience also changes how
    much damage it receives, with a size-dependent term; the commander's skill bonus (the French AI assigns one almost
    at once in live battles) being counted differently in the original's analyzer than in a live battle; reading more
    tooltips at several moments of a battle to see which factor changes when the model and the original part ways.
  - **How to continue:** pick one cause above, write a prediction first in a test under `crates/sim/tests/`, run the
    matching scenario with `oracle/` (new OOBs go in `oracle/mods/clausefree_oracle`), then add the result here.
    The Python mean-field copy of the model used in the analysis (it matched the Rust sweep to about 1%) was not
    kept in the repository; rewrite it if a quick check is needed.

### Terrain and rivers in land combat
- Status: oracle-verified for what the game shows and for the defender's losses (O4, 2026-12-01, `0fd124c5`);
  the duration is not explained (open lead); desert control and plains re-run done (O4b)
- Source: `common/terrain/00_terrain.txt` (revision `8873ec77`): attacker modifier `units = { attack = ... }` per
  category: forest −0.15, hills −0.25, mountain −0.5, urban −0.3, jungle −0.3, marsh −0.4; plains and desert none.
  `NDefines.NMilitary.RIVER_CROSSING_PENALTY = -0.3`, `RIVER_CROSSING_PENALTY_LARGE = -0.6`; `rivers.bmp` indices
  0–6 are small rivers, 7–11 large (`RIVER_SMALL_START_INDEX`, `RIVER_SMALL_STOP_INDEX`, `RIVER_LARGE_STOP_INDEX`).
  The `infantry` sub-unit has no terrain modifiers of its own in 1.20. Wiki ("Land battle", read 2026-12-01): the
  attacker receives attack **and breakthrough** penalties in rough terrain and −30% / −60% crossing a river; all
  combat factors multiply, the product is at least 1%.
- Ours: `sim::land_combat::Setup::terrain` (from `terrain_attack` of the defender's province's category) and
  `Setup::river`, multiplied: `(1 + terrain) × (1 + river)`, at least 0.01, on the attacker's attack and, while
  `Guesses::terrain_on_breakthrough` is on (default, wiki), on its breakthrough. Guesses: the defender's province
  decides the terrain; a river counts when it runs along the shared border (any river pixel on it).
- Oracle O4 (`oracle/README.md`): ENG–FRA border pairs in forest, hills, jungle, desert, and forest across a small
  river, found by scanning the map files. Predictions in `crates/sim/tests/land_combat_o4.rs`: with the penalty on
  breakthrough too, the battle shortens (forest −7%, hills −12%, jungle −15%, forest and river −19% against plains);
  on attack only, it barely changes (−1 to −2%) and only the defender's loss falls.
- Oracle O4 result (2026-12-01, revision `0fd124c5`, numbers in `oracle/README.md`):
  - **What the game shows (verified).** In the forest + small river battle the attacker's soft attack tooltip lists
    river crossing −30%, terrain −15%, experience −25% and offensive tactic +5%, and shows 36.0 × 46.85% = 16.8; its
    breakthrough tooltip lists the same river, terrain and experience lines, 18.0 × 44.62% = 8.0. The percentages are
    the **products** 0.7 × 0.75 × 0.85 × 1.05 = 0.4686 and 0.7 × 0.75 × 0.85 = 0.4463 (cut, not rounded), so the
    factors multiply, and terrain and river apply to the attacker's breakthrough as the wiki says. The defender's
    attack and defense show no terrain or river line. No commander on either side, so the bridge tactics of
    `common/combat_tactics.txt` (`skill > 2` or `> 3`) could not be picked.
  - **Defender's losses (verified).** Against plains (O2: 662 h, 20.79 organisation, 394 manpower) the defender's
    organisation loss per hour is ×0.849 (forest), ×0.749 (hills), ×0.698 (jungle), ×0.592 (forest + river), against
    attack factors 0.85, 0.75, 0.70 and 0.595; manpower follows the same ratios. The attacker's damage output is
    proportional to the multiplied attack factor.
  - **Duration (not explained).** Forest 660 h, hills 662 h, jungle 679 h, forest + river 616 h, against plains
    662 h; the attacker always ends at 59.09–59.10 organisation lost. One battle varies by about 21 h (O2b), so a
    1000-run mean by about 0.7 h: forest −2 h is at the edge of noise, jungle +17 h and river −46 h (−7%) are real.
    Neither prediction fits: "attack and breakthrough" (our default) predicted −7%, −12%, −15%, −19%; "attack only"
    −1%, −1%, −1%, −2%. Terrain alone behaves like "attack only" although the tooltip shows a lower breakthrough; the
    river shortens the battle by a third of what our model gives it. Our model makes the attacker's losses depend on
    its breakthrough much more strongly than the original does, at least in this range (13.5 down to 8.0).
  - **Controls (O4b, verified, `0fd124c5`).** Plains again (`CF_ORACLE_INF6_A/B`): 662 h, defender 20.78
    organisation, 394 manpower, 39.508 equipment, the same as O2 on `8873ec77`, so the comparison holds across the
    game update. Desert (British Somaliland → French Somaliland): 662 h, 20.81, 395, 39.559, the same as plains, as
    the terrain file says (desert has no attacker modifier). The defender's equipment lost follows the attack factor
    too (0.847, 0.748, 0.716, 0.551 of plains, per battle).
  - Ours unchanged: `Guesses::terrain_on_breakthrough` stays on, because that is what the game displays; the
    duration error belongs to the open question of how breakthrough enters the attacker's damage taken (the
    1-1 and unequal battles are off by 15–25% for an unknown reason too). Combat tuning stops here (project goal,
    2026-12-01).
  - The first desert pair (North Darfur → B.E.T.) could not start: both states are `impassable = yes`. The control was
    re-run as O4b with British Somaliland → French Somaliland.

### Divisions at the start
- Status: guess for the equipment choice and the equipment share; the files load completely; design stats are a
  guess until oracle O6
- Source: `oob = "..."` / `set_oob = "..."` in `history/countries/*`; `history/units/*` (see "Orders of battle");
  `enable_equipments` of `common/technologies/*`; equipment `archetype` and `year` (`common/units/equipment/*`).
- Behaviour: every country starts with the divisions of its order of battle. Which equipment variant they carry is
  not measured.
- Ours: `sim::army::start_army` (called by `World::from_database`) creates every division of each country's
  `oob`, countries in tag order, divisions in file order, ids from 1, at full strength and organisation.
  Guesses: each archetype is filled with the newest (`year`, then name) equipment without module slots that one of
  the country's starting technologies (`CountryHistory::start`, the DLC `if` blocks included) enables without a
  `limit` (`sim::army::start_equipment`). Equipment with module slots (the No Step Back tank chassis, planes, ships)
  is a frame whose stats come from a design's modules; it is never chosen this way: a division gets a design only
  where its order of battle names one (`force_equipment_variants`, see "Equipment designs"), and is left out
  otherwise rather than built from a bare frame (a light tank chassis alone has no gun: the smallest cannon module
  adds 10 soft attack and 25 piercing); the equipment share is the
  division's `start_equipment_factor`, else the file's, else 1. Technology, doctrine and country modifiers are not
  applied to the stats (script layer, M5). Divisions whose template cannot be computed (no equipment of a needed
  archetype, for example artillery for a country without artillery technology) or whose location is not a land
  province are left out and reported (`World::from_database_reported`).
- The order of battle, technologies and designs are the ones `CountryHistory::start` gives with the DLC present (see
  "Country history", "Equipment designs"). With the installed game (`0fd124c5`, all DLC) 1378 divisions of 269
  templates are created and 43 left out: 10 name an order of battle that does not exist (an original defect, see
  "Country history"); 18 use artillery that no starting technology of SER (`YUG_1936`) or KAT (`COG_1936`) enables; 5
  of BEL need a light tank destroyer chassis that no starting technology enables; 10 need a tank design (ITA 3, JAP 3,
  the US cavalry with light tank recon 3, SLO 1) and their order of battle names none (which design the game gives
  them is unmeasured). History: 634 divisions before the conditional orders of battle were read, 1322 before the
  conditional technologies, 1348 before designs.
- Test: `crates/sim/tests/slice_real.rs` (`slice_on_the_real_game`), `crates/data/tests/start_oob.rs`

### Wars
- Status: knowingly-simplified (placeholder for the slice)
- Source: the effect `declare_war_on` (`documentation/effects_documentation.md`).
- Ours: `World::wars` holds pairs of countries at war; the command `DeclareWar` adds one. No war goals,
  justification, factions, allies, peace or war score. Countries at war may enter each other's provinces; nobody
  else's (no military access).
- Test: `crates/sim/tests/slice.rs` (`foreign_ground_needs_a_war`)

### Battles in the world
- Status: guess (built on the one-on-one model of "Land combat resolution", whose own status applies)
- Source: wiki ("Land battle", read 2026-12-07) describes several divisions per side, combat width, reserves
  (2% chance an hour to join) and targeting (each division's engagement width is twice its own width,
  `NDefines.NMilitary.ENGAGEMENT_WIDTH_PER_WIDTH = 2.0`; uncoordinated attacks spread by width, coordinated ones on
  a priority target). None of that is modelled yet.
- Ours: `sim::battle::LandCombat`, hourly, after movement. A battle opens in a province when a division moves
  towards it while it holds divisions of a country at war with the mover's owner. Each hour the attackers are the
  divisions still moving into it, the defenders every division in it at war with an attacker (retreating ones
  excluded on both sides). **One pair fights at a time**: the first attacker (joining order) and the first defender
  (id order) that can fight; a defender that cannot fight retreats, an attacker that cannot fight gives up its
  order. The pair fights with `Fighting::hour` (`Guesses::best_fit`, no combat tactics, the terrain of the province,
  no river, night from the clock's hour). The loser of a pair: a defender retreats to the neighbouring province of
  its own country with no enemy division (cheapest edge, then lowest id), or is destroyed if there is none; an
  attacker gives up its order and stays. Experience gained is kept when the pair ends. Strength, organisation and
  equipment are written to the divisions every hour, so one division in two battles loses in both.
- To do: several divisions and targeting, width and reserves (M4 step 4, each with its own oracle scenario);
  tactics (triggers, M5); rivers in battle (`rivers.bmp` not read yet); what really happens to a division that
  cannot retreat.
- Test: `crates/sim/tests/slice.rs`; `crates/sim/src/land_combat.rs` (`battle_results_are_pinned`: the hourly
  split of the loop changes no result of `battle_with`)

### Land movement
- Status: partly measured by oracle O5 (2026-12-10: edge lengths and hourly progress of AI divisions read from hourly
  plain-text saves); the rest wiki-only and guesses
- Source: wiki ("Terrain", "Paths", read 2026-12-07): the path between two adjacent provinces is the straight line
  between their centres, traced on a pixel grid; its terrain and length give its movement cost; a terrain's movement
  cost "increases the distance units have to travel by this factor" (`movement_cost` in
  `common/terrain/00_terrain.txt`: plains 1.0, forest and hills 1.5, mountain and marsh 2.0, urban 1.2, desert 1.05,
  water 1.0). Defines: `NGame.MAP_SCALE_PIXEL_TO_KM = 7.114`; `NMilitary`: `INFRASTRUCTURE_MOVEMENT_SPEED_IMPACT =
  -0.05` ("per infrastructure below maximum"), `COMBAT_MOVEMENT_SPEED = 0.33` ("speed reduction base modifier in
  combat"), `RETREAT_SPEED_FACTOR = 0.25` ("speed bonus when retreating"), `ZERO_ORG_MOVEMENT_MODIFIER = -0.8`
  ("speed impact at 0 org"), `LOW_ORG_FOR_ATTACK = 0.3` ("at what org % we start affecting speed when doing hostile
  moves. scales down ZERO_ORG_MOVEMENT_MODIFIER"), `ORG_LOSS_FACTOR_ON_CONQUER = 0.2` ("percentage of (max) org loss
  on taking enemy province"); `LAND_SPEED_MODIFIER = 0.05` ("basic speed control").
- Measured (O5, `oracle/README.md`): a division's save keeps `location`, `previous` and `movement_progress`; progress
  grows by a constant each hour and what is left beyond an edge carries to the next (24.17003 on an edge of 24 left
  0.17003). Infantry of 4 km/h (Soviet "Strelkovaya Diviziya", 9 infantry and support artillery) gained 1.0 an hour,
  cavalry 1.25: **progress per hour = speed / 4**. Edge lengths (progress before + gain − progress after) of 10 land
  edges: **the sum over the 8-connected pixel line between the two centres, both ends included, of `movement_cost /
  3`** of each pixel; with the terrain of the province each pixel belongs to, 5 edges match to the last digit (13
  forest pixels 6.5; 10 and 7 hill pixels 5 and 3.5); with each pixel's terrain from `terrain.bmp` (palette index →
  graphical terrain → category) 7 match (also 14.16666 and 11.16666 on two plains-to-forest edges). The other three
  (10125→12097 4.63333, 7110→4164 3.2, 4780→7800 8.66666) are 1 to 3 pixels of other terrain off with every variant
  tried (lines from the game's unit positions too); the cause is not found. The offsets between the two provinces'
  centres we compute equalled those of the game's unit positions (`map/unitstacks.txt`, z counted from the bottom)
  for all 20 provinces; the absolute row differs by 1 or 2 pixels.
  Infantry entering provinces 1 to 3 infrastructure levels below the maximum moved at full speed: **the
  infrastructure penalty is not applied** (what `INFRASTRUCTURE_MOVEMENT_SPEED_IMPACT` does is unknown). The old
  hypothesis (4-connected line, `speed / MAP_SCALE_PIXEL_TO_KM`) was 3 to 5 times slower than the game and is
  dropped. Sea moves (naval transport) gained 0.54 to 0.60 an hour; not modelled.
- Ours (`sim::movement`): the graph has the land provinces outside `impassable` states, joined where their pixels
  touch (not across the left-right seam) and by `sea` lines of `adjacencies.csv`, minus `impassable` lines (10 028
  provinces, 26 508 edges, 146 sea crossings, 92 borders removed with the installed game, `0fd124c5`); edge costs
  and hourly progress as measured above (`PIXEL_COST_DIVISOR = 3`, `SPEED_DIVISOR = 4`), the progress multiplied by
  `max(0, 1 + modifiers)`. Guesses:
  - a centre is the mean of the province's pixels, rounded down; the line's pixels are rounded as in
    `movement::trace_cost`; each pixel takes its `terrain.bmp` terrain (its province's where the bitmap is missing
    or the index has no category with a cost); the cost is computed once per pair (from the lower id) and used both
    ways;
  - the modifiers: the retreat bonus and low organisation (`ZERO_ORG_MOVEMENT_MODIFIER` at 0 organisation; on hostile
    moves scaled from 0 at `LOW_ORG_FOR_ATTACK` of full organisation to the full value at 0);
  - at most one province a hour; what is left at the end of a path is dropped; a new order starts at 0;
  - while attacking a defended province progress is multiplied by `COMBAT_MOVEMENT_SPEED` and capped at the edge
    cost, so the division enters only when no defender is left;
  - paths are the cheapest through provinces controlled by the owner or by a country at war with it (ties to the
    lower id); entering an enemy-controlled province takes control of it (`World::province_control`; its state
    follows by oracle O9's rule, see "Occupation") and costs `ORG_LOSS_FACTOR_ON_CONQUER` of full
    organisation.
- Unexplained: one infantry division of the same 4 km/h template gained 0.75 an hour (weather, supply or
  organisation?); `LAND_SPEED_MODIFIER` and `MAP_SCALE_PIXEL_TO_KM` play no part we could see.
- Organisation while moving and at rest: see "Organisation regain" (oracle O7).
- Not modelled yet: rivers (`RIVER_CROSSING_SPEED_PENALTY*`), supply, weather,
  fuel, attrition, strategic redeployment, naval transport, the empty-type adjacencies with rules (7, triggers).
- Test: `crates/sim/src/movement.rs` (line tracing with the O5 edges, paths), `crates/sim/tests/slice.rs` (carry-over,
  infrastructure), `crates/sim/tests/slice_real.rs` (7 O5 edges on game data, the graph is symmetric, every
  starting division stands on it)

### Organisation regain
- Status: **verified** by oracle O7 (2026-12-09, `0fd124c5`, all DLC) for six-battalion infantry at infrastructure
  2, 3 and 4, at rest and marching; the edges of the low/high bands and a negative sum are guesses
- Source: the game's tooltip on a division's organisation bar (selection panel, "Hourly Recovery", localisation
  `MORALE_TITLE`, `ORG_REGAIN_INFRA2`, `LOW_ORG_REGAIN`, `HIGH_ORG_REGAIN`) and hourly readings of organisation (shown
  cut to whole numbers) over about 120 hours, `oracle/README.md` O7. Defines (`NMilitary`): `INFRA_ORG_IMPACT = 0.5`,
  `RELIABILITY_ORG_REGAIN = -0.3`, `RELIABILITY_ORG_MOVING = -1.0`, `HOURLY_ORG_MOVEMENT_IMPACT = -0.2`,
  `FASTER_ORG_REGAIN_LEVEL = 0.25` / `_MULT = 1.0`, `SLOWER_ORG_REGAIN_LEVEL = 0.80` / `_MULT = -0.5`. The recovery
  stat's own description: "How much extra organization can be regained hourly when not in combat".
- Behaviour: each hour out of battle a division gains `recovery × (1 + terms)`, the terms added:
  infrastructure `INFRA_ORG_IMPACT × (level / 5 − 0.5)` (seen −5%, +5%, +15% at 2, 3, 4); reliability
  `RELIABILITY_ORG_REGAIN × (1 − reliability)` at rest (−3% at 90%) but `RELIABILITY_ORG_MOVING × (1 − reliability)`
  while moving (−10%); moving `HOURLY_ORG_MOVEMENT_IMPACT` (−20%); +100% below 25% of full organisation; −50% above
  80%. Tooltips: 0.336 (Warsaw, 45/60), 0.606 (Kielce, 9/60), 0.126 (Polesie, 60/60), 0.045 (Polesie, marching,
  60/60). The band is chosen by the level at the start of the hour (14.63 → 15.26, then 0.336 an hour). Despite the
  define's comment ("how much org is lost every hour while moving") moving only lowers the regain: a division at
  60/60 marched 32 hours and stayed 60/60; zeroed while marching through Kielce it gained 0.525 an hour (4 after 9 h,
  11 after 22 h). The recovery rate is the average `default_morale` (O3 0.28, O3b 0.20); the average reliability is
  the mean over battalions of each battalion's mean over its equipment types, whatever the amounts (O3 88.6%, O3b
  85.0%; weighting by amounts would give 89.6% and 88.9%).
- Ours (`sim::organisation`, system `OrgRegain`, after movement and combat each hour): the same formula with the
  state's starting infrastructure; organisation kept within 0 and full.
- Guesses: strictly below 25% and strictly above 80% (the edges were not hit exactly); the sum is not clamped, so it
  can turn negative (only below infrastructure 1 at high organisation while moving); every attacker and defender
  listed in a battle counts as in combat, also those waiting for their turn in our one-pair battles; reliability
  above 100% counts as a bonus; a battalion without equipment counts 100%; the order of regain within the hour.
- Not modelled: supply (`OUT_OF_SUPPLY_MORALE`), modifiers (`army_org_regain`, `local_org_regain`,
  `army_morale_factor`), recent paradrops, reliability bonuses of support companies.
- Test: `crates/sim/src/organisation.rs` (tooltips and every hourly reading of O7), `crates/sim/tests/organisation.rs`
  (O7 on game data), `crates/sim/tests/division.rs` (O3/O3b recovery and reliability), `crates/sim/tests/slice.rs`

### Research
- Status: core measured by oracle O8 (2026-12-10: the research screen and plain-text saves of a 1936 game)
- Source: defines `NTechnology.BASE_TECH_COST = 110` ("Base cost for a tech. multiplied with tech cost and ahead of
  time penalties"), `BASE_YEAR_AHEAD_PENALTY_FACTOR = 2`, `BASE_RESEARCH_POINTS_SAVED = 30` ("Base amount of research
  points a country can save per slot"), `MIN_RESEARCH_SPEED = 0.1`, `NCountry.BASE_RESEARCH_SLOTS = 2`; the
  technology files; country history `set_research_slots`; wiki pages "Research" and "Technology modding" (read
  2026-12-09) as hypotheses.
- Measured (O8, `oracle/README.md`): the saves keep each technology's `research_points`; a researched one of cost
  1.5 has 165, so a technology needs `BASE_TECH_COST × research_cost` points (the wiki's "100 days" for cost 1 is
  wrong). A slot adds `1 + bonus` points a day: Poland (no bonus) +1, Albania +1.05, Germany +1.01. The research
  screen showed, for Poland on 10 January 1936 at 15:00, 537 days for `infantry_weapons2` (cost 1.5, 1938), 888 for
  `improved_infantry_weapons` (2, 1939), 1143 for `improved_infantry_weapons_2` (2, 1940), 971 for
  `support_weapons3` (1.5, 1940), and 535 days for the first on 13 January at 20:00; the slots showed 100, 155 and
  210 days left after 10 points. The continuous form of the wiki's shrinking penalty (each day's points divided by
  `1 + 2 × years until 1 January of start_year`) gives 537.3, 888.1, 1143.7, 971.7 and 535.4: the screen shows its
  whole part. A technology becomes current on 1 January of its `start_year` (the five fits need that date).
- Ours (`sim::research`): progress in research points as above, counted at each midnight with the day's penalty.
  An empty slot saves days up to `BASE_RESEARCH_POINTS_SAVED`; they are spent on the next technology put in it. A
  technology needs one of the technologies whose `path` leads to it (if any), all of its `dependencies` and none of
  its `XOR`. Countries start with the technologies of their history (with DLC `if` blocks run) and its top-level
  `set_research_slots`, else `BASE_RESEARCH_SLOTS` (Poland 3, Germany 4: the save's `research_slot` agrees).
- **Guesses:** our daily count finishes the five technologies above one day later than the screen's number (538 for
  537); whether the game finishes on that day or the one before is unmeasured (it needs a research run to its end).
  An idle slot saves one day a day; saved days count at the rate of the day they are spent; progress past
  completion is lost; progress on a technology taken out of its slot is kept (the O8 attempt to swap a slot opened
  the design-organisation dialog and was not finished).
- Not modelled yet: every research bonus (ideas, technologies such as `research_speed_factor`, difficulty, laws,
  design teams, licences, technology sharing, limited-use and ahead-of-time bonuses), `research_cost_coeff` of paths,
  what a `dependencies` value means; technologies with an `allow` trigger (133, mostly `always = no` and special
  projects) or `is_special_project_tech`, and those outside a non-doctrine research folder the installed DLC show
  (`technology_folders` `available`, only `has_dlc`, `NOT` and `OR` in the files: `naval_folder` without Man the Guns,
  `mtgnavalfolder` with it), cannot be chosen; a completed technology only becomes known (its unlocks and modifiers
  do not reach the world yet).
- Test: `crates/sim/src/research.rs` (`oracle_o8_research_days_ahead_of_time`), `crates/sim/tests/research.rs`
  (game data), `crates/sim/tests/slice.rs`

### Production
- Status: core measured by oracle O8 (2026-12-10: production lines of every country in daily plain-text saves)
- Source: defines `NProduction.BASE_FACTORY_SPEED_MIL = 3.5`, `POWERED_FACTORY_SPEED_MIL = 4.5`,
  `BASE_FACTORY_START_EFFICIENCY_FACTOR = 10` and `BASE_FACTORY_MAX_EFFICIENCY_FACTOR = 50` ("expressed in %"),
  `BASE_FACTORY_EFFICIENCY_GAIN = 1`, `BASE_FACTORY_EFFICIENCY_BALANCE_FACTOR = 0.1`,
  `EFFICIENCY_LOSS_PER_UNUSED_DAY = 1` ("efficiency is tracked per factory slot in the production line"),
  `MAX_MIL_FACTORIES_PER_LINE = 150`; buildings with `military_production = 1` (`arms_factory`); the equipment
  files and `common/units/equipment/_documentation.md` (land, naval and air `type`s, `max_military_factories`,
  `can_be_produced`); state history `buildings`; wiki "Production" (read 2026-12-10) as hypotheses.
- Measured (O8, `oracle/README.md`): a line in the save has `produced`, `active_factories`, `speed` (output a day),
  `cost` and `factory_efficiencies` (all 150 slots, in percent to five decimals). Day to day: the day's output is
  the previous `speed` (efficiency before that day's growth) and what is left over carries (1.82532 + 2.25634 − 4 =
  0.08166); `speed` = output per factory × sum of the used slots' efficiencies / 100; efficiency grows by `0.001 ×
  cap² / current` (cap 50: step × efficiency = 2.500 ± 0.0006 every day; cap 53 lines give 2.8096, 0.02% off,
  so the game computes with more precision than it writes); unused slots lose 1 point a day and stop at 10. No
  country lacked energy in January 1936 (`energy_production_cost` need 0 for all 439), and Guangxi, with no
  modifiers at stability 50%, made exactly 4.5 a day per factory at 100%: the base is `POWERED_FACTORY_SPEED_MIL`.
  Other countries ranged from 1.15 to 5.66 (stability, laws, ideas: `stability_good_modifier` and
  `stability_bad_modifier` in `common/modifiers/00_static_modifiers.txt` give up to +20% and −50%), and caps from
  15 to 68 (design organisations, ideas). Starting lines (the start save against `GER_1936_nsb`,
  `GER_1936_air_bba` and `POL_1936`): the orders of battle a country's history sets run their `instant_effect`;
  each `add_equipment_production` opens a line, land order of battle first, then air, with `requested_factories`,
  `progress` as a share of one unit's cost and every slot at `efficiency` percent, at most the cap (`efficiency =
  100` shows as 50 or 53); the start save already shows one day of production (Germany's rifle line: 0.1 × 0.5 +
  5.283 × 500% = 26.465, 52 rifles and 0.465 left; used slots 50 → 50.05618 at cap 53, the others 49). The number
  of lines per country equals the save's for every country once designs are counted (169 lines; we open the 145
  without a design). A line keeps all 150 slots: Germany's third line went from 1 to 4 factories, and the added
  slots kept their decayed efficiency (49 → 48, then 48.05208 → 48.10412), so a factory added to a line takes its
  slot's efficiency, not the base (the wiki's claim is refuted).
- Ours (`sim::production`): efficiencies in percent; each day a line adds `POWERED_FACTORY_SPEED_MIL × sum of the
  used efficiencies / 100` of production cost, then the used slots grow and the unused ones decay as measured; a
  unit goes to the stockpile for each `build_cost_ic` reached. Lines take the country's factories in their order,
  each at most `MAX_MIL_FACTORIES_PER_LINE` or the equipment's `max_military_factories`. Equipment can be produced
  if it is not an archetype, not `is_buildable = no`, has a positive cost, no module slots, no `can_be_produced`
  trigger, only land, air or `train` types (the wiki says military factories make railway equipment), and a
  technology the country knows enables it without a condition. States start with the undated levels of their
  military factory buildings (Brandenburg 5); our count gives Germany 28 and Poland 11 at the start.
- **Guesses:** the wiki's `0.001` is `BASE_FACTORY_EFFICIENCY_GAIN × BASE_FACTORY_EFFICIENCY_BALANCE_FACTOR / 100`;
  a new line opened by a command starts every slot at the base; a starting line without `efficiency` starts at the
  base (none in the game files); `creator` of plain equipment and the technologies are not checked for starting
  lines; a country uses the factories of the states it owns and
  controls (none of an occupied one); removing a line loses its progress; the order research, then production,
  within a day; the step is cut to five decimals (the game is within 0.00001 a day).
- Not modelled yet: energy shortage (unpowered factories at `BASE_FACTORY_SPEED_MIL`; how energy is counted is
  undocumented); factory output, efficiency cap and growth modifiers (Germany's 5.283 and cap 53 above);
  starting lines of designs (`version_name`, 24 land and air ones in 1936) and with an `amount`;
  strategic resources (`PRODUCTION_RESOURCE_LACK_PENALTY`); consumer goods and civilian factories; licences;
  conversion; changing a line's equipment (`BASE_FACTORY_EFFICIENCY_*_CHANGE_FACTOR`); designs (tanks, planes,
  ships), dockyards, railway guns; starting stockpiles; equipment reaching divisions; buildings inside an `allowed`
  trigger.
- Test: `crates/sim/src/production.rs` (`oracle_o8_efficiency_steps`, `oracle_o8_output_carries_over`,
  `oracle_o8_start_line_of_an_order_of_battle`, `a_slot_keeps_its_efficiency_when_factories_are_added`),
  `crates/sim/tests/production.rs` (game data: Germany's and Poland's starting lines), `crates/sim/tests/slice.rs`;
  `cargo run -p sim --example start_lines` counts the starting lines per country

### Map rendering
- Status: facts from shipped shader files (read for facts only, see `CONTRIBUTING.md`) and data files; guesses
  marked. First screenshots of the original exist (oracle M1, next entry); nothing in this entry has been compared
  with them in detail yet.
- Terrain atlas (`gfx/FX/constants.fxh`, `standardfuncsgfx.fxh`, `pdxmap.shader`): `map/terrain/atlas0.dds` holds
  `MAP_NUM_TILES = 4` × 4 tiles of `TEXELS_PER_TILE = 512` texels (`ATLAS_TEXEL_POW2_EXPONENT = 11`, 2048 texels).
  Tile number n is column n mod 4, row n div 4 from the top. The tile of a map pixel comes from `terrain.bmp`
  through the graphical terrain table (`common/terrain/00_terrain.txt`, `terrain = { name = { type color = { index }
  texture } }`; the file's comment says `color` is the index in `terrain.bmp`'s colour table). Tiles repeat
  `TERRAIN_TILE_FREQ = 128` times over the map height (x scaled by width / height, so tiles are square). The shader
  blends the tiles of the four nearest map pixels bilinearly.
- Colour map (`pdxmap.shader`, `GetOverlay` in `standardfuncsgfx.fxh`): `colormap_rgb_cityemissivemask_a.dds`
  (2816 × 1024, half the map; alpha = city lights mask) is blended over the tile colour with the "overlay" blend in
  gamma space (`ToGamma` = power 0.45, `ToLinear` = power 2.2), then mixed with `COLORMAP_OVERLAY_STRENGTH = 0.75`.
- Normals (`pdxmap.shader`): `world_normal.bmp` (half the map) read as `.rbg - 0.5`: red east-west, **blue up**,
  green north-south.
- Water (`pdxwater.shader`): height divided by `95.7 / 255`, shore fade between 0.954 and 1 of that, so the water
  level is 95.7 on the heightmap's 0..255 scale. Checked on 1.20 data: every sea pixel has height 89, 99.2% of lake
  pixels and 2.0% of land pixels (coast) are below 96. Underwater pass (`pdxmap.shader`): tint = colour map ×
  `WATER_COLOR_LIGHTNESS = 0.5`, faded into the sea-floor texture between heights 5.3 and 13.0 (world units), floor
  texture repeating every 32 map pixels (`MAP_SIZE / 32`). The surface adds refraction, a reflection cube map,
  Fresnel, waves and ice.
- `terrain.bmp` on 1.20 uses indices outside the graphical table on 53 pixels (48, 61, 63, 64, 74, 77, 80).
- Ours (`render::terrain`, CPU, one atlas texel per map pixel, i.e. the atlas mip level with 16 texels per tile):
  tile of the pixel's own index (no blending of neighbours, which only matters close up); colour map overlay as
  above; water where the height is below 95.7, coloured by the underwater formula with `colormap_water_0.dds` as
  the tint. Pixels with an index outside the table get a neutral grey under the colour map.
- Guesses: texture values are gamma-encoded and the power 2.2 is used both ways; the shader's `MAP_POW2_X/Y` (set by
  the engine, not in the files) are 1; world height = heightmap / 10; the underwater tint is `colormap_water_0`;
  normal-map green grows northwards; relief shading with a made-up sun direction (`render::terrain::TerrainStyle`).
  Left out: the water surface (reflection, Fresnel, waves), snow, mud, ice, shadows, point and city lights, fog of
  war, distance fog, the day-night cycle, rivers.
- `map/terrain/*_0/_1/_2.dds`: each next file is half the size and only `_0` has mip levels; presumably the texture
  quality setting (not checked).
- The DDS files are DXT1, DXT5 or uncompressed 32-bit BGRA, plus two cube maps (`reflection*.dds`); all others decode
  (`crates/dds/tests/decode.rs`).

### Border lines
- Status: facts from data files and a shipped shader file (read for facts only); several guesses, one calibrated
  against the oracle M1 screenshots. Compared by eye at four zoom levels (2026-12-03), not by numbers. The
  demilitarised highlight (pulse and blending) measured by oracle M3 (2026-12-03); the blending of the plain lines
  by oracle M4 (2026-12-04).
- Behaviour (facts):
  - Borders are strips of `NGraphics.BORDER_WIDTH = 1.5` world units (= map pixels) drawn over the map and blended by
    the texture's alpha (`gfx/FX/border.shader`: `src_alpha` / `inv_src_alpha`; the texture is read with the strip's
    width as one texture axis, clamped, and its length times `BORDER_TILE = 0.4` (`constants.fxh`) as the other,
    repeating; mip bias −0.5, at most mip level 4). The shader also applies the shadow, fog of war (`BORDER_FOW_
    REMOVAL_FACTOR = 0.8`), distance fog, day-night shading and a pulsing selection colour.
  - Textures `map/terrain/border_{country,state,province,sea,sea_region,impassable}_{0,1,2}.dds`. Measured on level 0
    (1.20): across the strip they are constant along their length except `sea_region` (alpha varies by up to 13 / 255
    at its edges) and `impassable` (a brown pattern). Province: black, alpha 179 / 255 over the middle 1/8 of the
    width; state: black, alpha 114 over about 1/3; country: colour (24, 26, 43), alpha 207 over about 0.27 with
    fainter fringes on both sides (not symmetric); sea: black, a soft peak of alpha 114; sea region: black, a soft
    peak of alpha 219 over most of the width.
  - `PROVINCE_BORDER_FADE_NEAR = 200`, `_FAR = 300`, `STATE_BORDER_FADE_NEAR = 400`, `_FAR = 500`
    (`00_graphics.lua`, no comment on their unit).
  - Highlight (`border.shader`, numbers only): strength = `smoothstep(0, 1, 0.8 − |across − 0.5| + 0.15 ×
    sin(2.5 × time))` × the highlight's alpha (`across` 0..1 over the strip); the highlight colour × (strength −
    0.35 × texel alpha, clamped) is added to the texel's colour, and the alpha becomes at least strength − 0.2.
    `BORDER_COLOR_DEMILITARIZED_R/G/B/A = 1.0, 0.06, 0.0, 0.9` (`NGraphics`). The shader's time is in seconds:
    oracle M3 timed the pulse at 2.50 rad/s (best fit over ten shots 0.667 s apart; period 2.51 s).
  - The strip's final alpha is that alpha times a factor the engine sets per draw (`vTime_Transparency.y`); its
    values are not in the files. Blending is `src_alpha` / `inv_src_alpha`.
  - Post-processing (`gfx/FX/downsample.shader`, `bloom.shader`, `restorescene.shader`, numbers only): a bloom
    pass adds a blurred bright-pass of the picture (`max(0, brightest channel − BRIGHT_THRESHOLD)`, then
    `x / (0.5 + x)`, plus the alpha channel as emissive); `BLOOM_WIDTH = 1.5`, `BLOOM_SCALE = 0.9`,
    `BRIGHT_THRESHOLD = 0.4` (`00_graphics.lua`); the blur weights are set by the engine, not in the files. The
    oracle settings have `draw_bloom=yes`, `draw_postfx=no`. Bloom is **not** what makes the red lighter (M3,
    below); ours has no bloom. `restorescene.shader` also holds, behind switches the engine sets (`COLOR_LUT`,
    `HDR`; which are on is not in the files): a colour cube look-up, an HSV shift, a multiplication by a colour
    balance and `Levels(0.04, 0.8)` (x → (x − 0.04) / 0.76, clamped); exposure and an "Uncharted 2" tone curve
    (A..F = 0.22, 0.30, 0.10, 0.20, 0.01, 0.30, white 11.2), then a power of 1/2.2. No colour cube texture was found
    among the game's files. The shader helpers `ToLinear` / `ToGamma` use the powers 2.2 / 0.45.
  - Demilitarised states at the start: `set_demilitarized_zone = yes` in the state's history (1.20: Rhineland 42,
    Moselland 51, Danzig 85, Samoa 726, Baden 978 written plainly; Bursa 340 inside `if = { limit = { has_dlc =
    ... } }`, not read). Impassable: `adjacencies.csv` lines of type `impassable` (93 on 1.20) and states with
    `impassable = yes` (21; Central Australia's line is commented out).
- Observed (oracle M1 shots, `target/m6/original/political_*`): province lines on land and at sea at `europe_x8` and
  `europe_max`; at `europe_x2` no province or state lines on land, but thin dark lines between countries, faint
  lines between sea provinces and darker ones between strategic regions at sea; fully zoomed out the sea lines are
  still continuous, faint, about one screen pixel wide. No line along coasts at any zoom. Demilitarised states
  are outlined in red on their land borders only (Rhineland at `europe_x8`; Danzig at `europe_x2`: red against
  Poland and Germany, none along its coast); at `europe_x8` the red band is about 10 screen pixels wide and its
  middle measures (203–212, 72–80, 57–83). Dashed red strait crossings are drawn too (not by us yet).
  Oracle M2 (2026-12-03, `target/m6/original2/`): the red pulses strongly. Seven shots of the same view 0.4 s
  apart: the reddest pixel on one spot of the line goes from (168, 62, 51) to (230, 69, 47) and back, and the
  number of clearly red pixels in a fixed area from 54 to 1289, so the band changes width as well as brightness.
  Red lines are also drawn between two adjacent demilitarised states (Rhineland | Moselland | Baden, at 28 and
  32 wheel steps). Oracle M3 (2026-12-03, `target/m6/original3/`): the same view as `rhine_n28` with
  `draw_bloom=no`, ten shots 0.667 s apart: the red is as light as with bloom (reddest pixels up to (235, 93, 84));
  at one point of the Rhineland | Westphalia state line the middle of the line goes from (121, 45, 47) at the
  pulse's bottom to (204, 62, 51) at its top, over ground of about (22, 42, 45). The shader's formula with the
  state texture predicts these within a few levels if the strip is blended in **linear light** (texels decoded from
  sRGB, blended, encoded again: mean error +3 in red, +4 in green, at most 15 at the pulse's top), and 50 to 70
  too dark if blended as stored values. Impassable borders (Himalaya, Sahara, at 21 and 28 steps): a thin brown line with a cross
  tick pattern, on the impassable adjacency pairs (Himalaya) and on the outline of impassable states (Algeria,
  Libya); between two impassable states (Algeria | Libya) the ordinary dark country line is drawn.
  Oracle M4 (2026-12-04, `target/m6/original4/`, 32 wheel steps, no rain or snow particles, no bloom, ten frames
  averaged; `oracle/tools/line_blend_fit.py`): province lines are 4 to 5 screen pixels wide with sharp edges and a
  flat core. Over 4629 crossings on grounds from dark (fields in Germany and Pomerania, luminance about 30) to light
  (Dutch sand, snow in Turkey, about 190), Japan on the night side included, fitted per channel: blended as stored
  values the lines would need an alpha of 0.40 (in R, G and B alike) **and a negative colour** (offsets −19, −15,
  −3 levels), impossible for a black texel; blended in **linear light** they need an alpha of 0.79, 0.75, 0.70 (the
  texture's: 179 / 255 = 0.70) and an offset of about zero (−0.004, −0.004, +0.001 in linear units). The night
  scene alone gives the same. So the plain lines blend in linear light, as the demilitarised highlight does. Not
  explained: over dark ground the cores are darker than any plain blend predicts (core about ∝ ground^1.7, where a
  blend gives ∝ ground), most in red and green, as a tone curve over the whole picture would do (see the
  post-processing above; not measured). The country line's core (8 px, about (27, 31, 57)) keeps its colour over
  grounds of 60 to 100: it is practically opaque, though its texels' alpha is 207 / 255 = 0.81; the engine-set
  alpha factor would explain it (not measured). Sea-region lines (about 20 px wide over water, soft): the alpha
  profile recovered in linear light has the texture's shape (widths at alpha 0.2 / 0.4 / 0.6 / 0.8 in the ratio
  1 : 0.75 : 0.54 : 0.38, texture 1 : 0.75 : 0.5 : 0.25); recovered from stored values it stays below the texture's
  peak (0.80 / 0.73 / 0.62 against 0.86).
  The straight north-south line the original shows in the sea at the east-west seam is a border: sea and
  sea-region borders lie exactly on the map's first column (`provinces.bmp`; counted in `render::borders::lines`).
- Ours (`render::borders`, drawn by `app/src/map.wgsl`, own code):
  - Line kinds (**guess** from the texture names and the shots): land against land by owner (country), state,
    province; sea against sea by strategic region (sea region) or not (sea); coasts and lakes get none.
  - Impassable (where: **matches** oracle M2 by eye): the borders of impassable adjacency pairs and the outline of
    impassable states (against land that is not impassable) take the impassable texture instead of their
    province, state or country line; the brown pattern along it is averaged away (profile, below).
  - Demilitarised: land borders between a demilitarised state and any other state take the state or country line
    with the highlight above, pulsing with the shader's sine at 2.5 rad/s (seconds since the window opened; held
    at 0 for `--screenshot`, or at `--time`); the profiles are prepared for 17 values of the sine and the two
    nearest blended. These strips are composited in linear light (**measured**, oracle M3: textures decoded with
    the sRGB curve, the highlight colour added as it is). They do not fade with the camera (the shots show them at
    `europe_x2`, where state lines are gone). Two adjacent demilitarised states get the line between them too
    (confirmed by oracle M2).
  - Geometry (**ours**): chains of pixel edges between one pair of provinces, from junction to junction, through
    the middles of the edges, smoothed 3 times with fixed ends. How the original builds and smooths its strips is
    not known; its lines are smooth.
  - The texture is reduced to its profile across the strip (mean over its length) and averaged over each screen
    pixel, so a line thinner than a pixel stays continuous and faint (**ours**, chosen to match the far-zoom shots;
    the original's mip bias and level limit are not copied). Which side of a line is which (the country texture is
    not symmetric) is arbitrary. Every kind is composited in linear light (**measured**, oracle M4; since
    2026-12-04): texels decoded with the sRGB curve, the map's value decoded, blended, encoded again.
  - All kinds have the width `BORDER_WIDTH` (**guess**: one width define for all).
  - Province and state lines fade linearly (**guess**) between the fade heights, compared with **0.8 × the map
    width in view** (**calibrated guess**, `app::view::BORDER_FADE_HEIGHT_PER_VIEW_PIXEL`): the heights cannot be
    the camera height of the country colours (1.7 × width), which would hide province lines at `europe_x8`; the
    shots bound the factor between 0.625 and 1.0. Sea, country and sea-region lines do not fade.
- Differences still seen (pairs `target/m6/borders/pair_*.png`): the original's lines are shaded with the terrain
  (shadow, night side); the strait markings and the selection outline are missing; at the closest zoom our state
  lines read as broad grey bands (the texture's width), the original's look narrower (cause not known). Our
  demilitarised red is about half as bright: (117, 31, 21) in the middle at `europe_x8` (`target/m6/borders2/`)
  against the original's (203–212, 72–80, 57–83); oracle M2 shows the original pulsing between about R 161 and
  230, so ours (the pulse's mean, not animated) is darker than even its darkest phase. Not explained;
  candidates: the original's distance fog (its whole map is paler than ours), a blending step not known. Not
  tuned by hand. Impassable lines (`target/m6/borders3/pair_*.png`): ours are wider and darker, without the tick
  pattern. Strait crossings are not drawn (drawn since; see "Strait crossings").
  After oracle M3 (`target/m6/pulse/`): our red at `--focus 563 --scale 0.125` goes from (133, 72, 52) to
  (189, 69, 39) over the pulse (before: (90, 51, 39) to (149, 36, 22)), as the measured blending predicts over our
  lighter ground; our red band is still wider and softer than the original's (same as the black lines' width
  difference above, cause not known). The plain lines blend in linear light too (**measured**, oracle M4, above);
  ours do so since 2026-12-04 (`target/m6/lines5/`, our closest zoom: a province line lets through about 0.35 of
  the ground's light, the original's at 32 steps 0.21 to 0.30 (the fit above, R to B); ours is about 3 screen
  pixels wide there, so its edge pixels are partly ground). Still open: the original's extra darkening over dark
  ground, the opaque country core, and why its lines are narrower than our model of their textures at 28 steps.
  The strait dashes: "Strait crossings".
- Test: `render::borders` unit tests (incl. the highlight, the pulse clock and steps, the sRGB curve),
  `crates/render/tests/borders.rs` (pulse profiles on the real textures; synthetic maps with
  impassable and demilitarised states; real map with `HOI4_DIR`: 35 786 lines, 823 539 segments on 1.20, of them
  437 impassable and 66 demilitarised lines), `data` loader test, `app::view` and `map_material` tests, oracles M1
  and M2 by eye and by pixel values, M3 and M4 by pixel values (`oracle/tools/line_blend_fit.py` repeats M4's fit).

### Strait crossings
- Status: facts from data files and a shipped shader file (read for facts only); sizes calibrated on the oracle
  shots; compared by eye (2026-12-03); the original's dash colour and opacity measured by oracle M4 (2026-12-04).
- Behaviour (facts):
  - `map/adjacencies.csv` lines of type `sea` (151 on 1.20) connect two land provinces over a sea province
    (`Through`). 12 give `start_x;start_y;stop_x;stop_y`; their rows count from the **bottom** of the map
    (Denmark near y = 1620 of 2048, Panama near 1009, New Britain near 550), and the two points lie 2 to 20 pixels
    apart, on the two coasts. Three name an adjacency rule: `KIEL_CANAL`, `PANAMA_CANAL`, `SUEZ_CANAL`.
  - The original draws a textured quad (`gfx/FX/strait.shader`: texture, distance fog, alpha blending) with
    `map/terrain/strait.dds`: 64 × 64, dark red (46, 4, 5) at alpha 191 in the middle 12 columns, two dashes of 24
    rows with gaps of 8 per repeat.
- Observed (oracle M1 `europe_x8`, oracle M2 `straits_*`): short rows of red dashes across the water between the
  two coasts, always an even number (2 or 4); at `europe_x8` a dash is 4 × 3 screen pixels with 1-pixel gaps; at 32
  wheel steps 20 × 17 with 5-pixel gaps (about 5 times larger). None over the Kiel canal. The dashes measure
  about (155, 97, 125) over water (155, 160, 188): far lighter and pinker than the texture blended by its alpha
  would give (about (69, 43, 51)); not explained. Bloom is ruled out by oracle M3; linear-light blending (which
  explains the demilitarised red, "Border lines") was not tested here: at `europe_x8` the dashes are smaller than a
  screen pixel and the `straits_max` shots are under rain and snow.
  Oracle M4 (2026-12-04, 32 wheel steps, no rain or snow particles, frames averaged): the dashes are **nearly
  opaque** and steady. Where the water under a dash changes by 14 levels between frames, the dash changes by 1 to 2
  (effective alpha about 0.85 in either colour space); they do not pulse. By day nine dashes (Denmark, Messina,
  Bosphorus) measure (136–155, 68–98, 96–128), about (142, 83, 106) at Messina; at night (Tsugaru, Japan) (127, 68,
  131) over water of (44, 86, 150). By day their red is **above** the water's own (water R 100 to 144, dash R 136
  to 155), which no blend of the texture's dark red (49, 4, 8) can give in any colour space, and their colour
  follows day and night, which `strait.shader` does not apply. So the colour seen does not come from `strait.dds`
  as the shipped shader draws it; where it comes from is not known. At this opacity the colour space of the blend
  hardly matters and was not determined.
- Ours (`render::straits`, drawn by `app/src/map.wgsl`, own code; guesses):
  - Ends: the given points (rows flipped, pixel centres), else the closest pair of coast pixels (next to water) of
    the two provinces; across the east-west seam when that is shorter. All 148 non-canal crossings of 1.20 are
    placed (lengths 1 to 30 map pixels).
  - Lines with an adjacency rule (the canals) are not drawn.
  - Quad 3 map pixels wide, the texture repeated a whole number of times (the length over 1.8 map pixels, rounded,
    at least once): **calibrated** on `europe_x8` with about 5.6 screen pixels per map pixel at Denmark (our
    `--scale 0.125` shows Denmark about 1.43 times larger than the original at 28 steps).
  - Look (**calibrated guess**, oracle M4, since 2026-12-04; `render::straits::styled_texture`): only the
    texture's shape is kept; every texel takes the colour (148, 72, 99) and its alpha is scaled so that the
    texture's most opaque texel (191) becomes 0.85. Both numbers come from nine day-time dashes: 0.85 from how
    little a dash follows the water under it, the colour as the one that, blended in linear light at 0.85 over each
    dash's water, gives the measured dash (averaged; the nine differ by 6 to 10 levels, lighter in lighter places).
    The original's colour follows day and night; ours does not (no day-night yet). Composited in linear light,
    without the distance fog.
- Differences still seen (`target/m6/lines5/`): before 2026-12-04 our dashes were dark red and half transparent
  (`target/m6/borders4/`); now (138, 70, 97) over our darker water, where the original measures (136–155, 68–98,
  96–128) over lighter water. The perspective of the original turns them into parallelograms.
- Test: `render::straits` unit tests (incl. the recoloured texture), `crates/render/tests/straits.rs` (synthetic
  map incl. the seam and the row flip; real map with `HOI4_DIR`), oracles M1 and M2 by eye, M4 by pixel values.

### Map camera, wrap-around and map modes (oracle M1)
- Status: verified by observation (screenshots, game 1.20.1.0.0fd1, settings in `oracle/README.md`, M1)
- Source: oracle scenario M1, 2026-12-02; shots in `target/m6/original/` (not committed)
- Behaviour:
  - The map wraps east-west: with the camera on province 1135 (westernmost land of `provinces.bmp`) Kamchatka and
    Alaska are on screen together, with no gap.
  - The camera is tilted (perspective). 32 mouse-wheel steps lead from fully zoomed out to the closest zoom; more
    steps change nothing. Fully out, the map width fills the window and a metal frame with the logo covers the top
    and bottom rows; the night side is darkened along a curved day-night line.
  - The terrain map mode keeps the country colours over the terrain; the terrain fill shows more strongly from about
    28 steps in, with state names and tinted railways. Close up (32 steps) both modes fade the country colour out
    and show 3D cities, buildings, trains and soldiers.
  - `goto_province <id>` glides the camera to the province (slowly at close zoom), leaves it selected (yellow
    outline, state in white) and is cancelled by moving the mouse.
- Ours: wraps east-west and, fully zoomed out, fills the window width (`app`, 2026-12-02; no line at the seam);
  straight-down camera, no frame, no day-night shading; `--mode terrain` has no political colour at all, `--mode
  overlay` (the default) lays the country colours over the terrain (next entry). The window draws with the GPU
  (`app/src/map.wgsl`, own code): full-resolution atlas, tiles of the four nearest map pixels blended bilinearly
  (water pixels' tiles left out of a coast's blend: **guess**, the original never shows a sea pixel's tile), mip
  levels (`colormap_rgb_cityemissivemask_a.dds` and `colormap_water_0.dds` ship without mip levels; ours are
  generated by 2 × 2 means). To be changed under M6.
- Test: oracle M1

### Country colours over the terrain
- Status: facts from data files and shipped shader files (read for facts only); several guesses, one of them chosen
  by comparison with the oracle M1 screenshots. Compared by eye at three zoom levels (2026-12-02), not by numbers.
- Behaviour (facts):
  - The owner's colour is laid over the terrain as a "gradient border": strongest on the country's edge (borders
    with other countries and coasts), weaker inside (`gfx/FX/standardfuncsgfx.fxh`, gradient border functions;
    `common/defines/00_graphics.lua`, `NGraphics.GRADIENT_BORDERS_*`).
  - Band width: `GRADIENT_BORDERS_THICKNESS_COUNTRY_LOW = 5.0` to `_HIGH = 25.0` pixels, chosen by country size
    between `GRADIENT_BORDERS_FIELD_COUNTRY_LOW = 300.0` and `_HIGH = 9000.0`; the define's comment: "country area
    in sum of pixels ... the value is squared, so fe. country of size 100x100pix = 10000".
  - How much of the interior is filled depends on the camera height: the camera term runs between `GB_CAM_MIN =
    100` and `GB_CAM_MAX = 350` and is clamped at `GB_CAM_MAX_FILLING_CLAMP = 0.8` when far; the fill fades over
    `GB_THRESHOLD = 0.05` and `GB_THRESHOLD2 = 0.25` of that term (`gfx/FX/constants.fxh`). With the camera at its
    highest the interior keeps 0.4 of the colour; close up only a thin band at the edge remains.
  - `GB_OPACITY_NEAR = 1.0`, `GB_OPACITY_FAR = 0.85` ("Transparency when camera is near/far"); where they apply was
    not looked at. In the simplified terrain map mode province colours use `NMapMode.MAP_MODE_TERRAIN_TRANSPARENCY =
    0.5` (land) and `MAP_MODE_NAVAL_TERRAIN_TRANSPARENCY = 0.8` (sea); not used yet.
- Guesses (ours, `render::overlay`):
  - Size = square root of the country's area in province-map pixels, compared with the field values; width
    interpolated linearly, clamped outside. With it every country of the 1936 start gets a band of about 5 to 6
    pixels. Chosen over comparing the plain area (which gives large countries a 25-pixel soft fade) because only
    it matches the narrow edge band with an even interior seen in the original at `europe_x2`.
  - Opacity falls linearly with the Euclidean distance to the edge, from 1 on the edge pixel to the interior
    floor at the band width; the colour is mixed with the terrain's gamma (sRGB) values.
  - The fade follows the camera height in the window (GPU); `--export` and the CPU painter use the far camera.
  - **Calibrated guess: camera height = 1.7 × the map width in view** (map pixels; `app::view::
    CAMERA_HEIGHT_PER_VIEW_PIXEL`). No file gives the height of the original's camera for a view: the
    `NFrontend.CAMERA_MIN_HEIGHT = 50` / `CAMERA_MAX_HEIGHT = 3000` defines belong to the main-menu block. The first
    guess (whole map width at height 3000, i.e. 0.53) left `europe_x8` with a thin band where the original fills
    the countries. Factors 1.0, 1.33 and 1.7 compared by eye with oracle M1 `europe_x8` (filled) and `europe_max`
    (no fill): 1.7 matches both. To be replaced by a measurement of the camera.
  - Water, unowned land and owners without a colour stay terrain.
- Differences still seen (oracle M1 pairs, `target/m6/gpu/pair_overlay_*.png`): the original's colours look paler
  (much of Europe has snow on 1 January 1936, which we do not draw yet) and darker on the night side; its coasts
  and country edges are smooth where ours follow the map pixels (stair steps at the closest zoom); no names,
  rivers, 3D objects or tilted camera in ours yet. Border lines: next entry.
- Test: `render::overlay` unit tests (incl. `camera_fade`), `crates/render/tests/overlay.rs` (synthetic map; real
  map with `HOI4_DIR`), `app::view` tests, oracle M1 by eye.
