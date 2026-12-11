# Roadmap

Milestones are numbered by dependency. Each one ends with something measurable. There are no dates: this is a
long-term volunteer project, and correctness comes before speed.

## Goal

Not a bit-exact copy. Within about a year there should be something an ordinary player can open and enjoy, that looks
and plays like the original and **does not suffer from its performance problems**: slowdown that builds up as
in-game time passes, and a simulation that runs on a single core. The start date is not the point (1936 or 1950);
the cure for the causes is. Exact reproduction of every formula is a means (it keeps behaviour trustworthy), not the end:
once a system is within a documented tolerance, it is closed and we move on.

Speed is never claimed before it is measured. That is why M4.5 exists.

| # | Milestone | Done when |
|---|-----------|-----------|
| M0 | Foundation | Workspace, documents, conventions, frozen prototype in `legacy/`. **(done)** |
| M1 | Parser + VFS | `clausewitz` parses **every** file of the base game and installed DLC with zero new errors (a baseline records the 39 files that are malformed in the original); `vfs` layers base/DLC/mod directories correctly. **(done; see crates `clausewitz` and `vfs`)** |
| M2 | Data model | `data` loads core definitions (countries, states, provinces, units, equipment, terrain, ...) with a coverage report; unsupported keys are listed, not dropped. **(done: provinces, terrain, countries, states, localisation, resources, unit categories, sub-units, equipment (with archetype inheritance), equipment modules (with slot inheritance), defines (Lua), orders of battle, buildings, technologies, ideas, equipment groups, characters, country history, continents, adjacencies, strategic regions (with weather), railways, supply nodes, ideologies, combat tactics, unit leader traits and skills, country leader traits and doctrines, all with full key coverage; national focuses, decisions, events, scientist traits, occupation laws and static modifiers load later, with the systems that use them)** |
| M3 | Headless core | `sim` runs the clock, a command queue, deterministic RNG and a state hash; a scenario runs N days headless and is bit-reproducible across runs and machines. **(done: crate `sim` with a 365-day hourly clock, ordered command queue with log and replay, PCG32, FNV-1a state hash, start world from data, deterministic parallel stages (rayon); golden hashes pin the results, and the result does not depend on build profile or thread count. CI reproduces both golden hashes, in debug and release, on Linux and Windows (x86-64) and macOS (ARM).)** |
| M4 | First oracle-verified system | Land combat reproduces measured results from the original within documented tolerances. Establishes the oracle workflow. **(in progress: plan in `docs/M4_LAND_COMBAT.md`, scenarios in `oracle/`)** |
| M4.5 | Profile the original | A written report of where the original spends its time and what grows with in-game time (per system, early game vs. late game, per-core load), measured as a black box (frame/tick timings, process counters; no disassembly). Lists the top causes and which ones our architecture avoids by design. **(done 2026-12-01: report in `docs/PROFILING.md`, 1936 to early 1944 measured per year, per system and per thread, with the top causes; 1944–1946 and a second run not measured)** |
| M5 | Script VM | Triggers/effects/modifiers/scopes execute; events and on-actions run; coverage tracked against `documentation/`. |
| M6 | Map parity | Map rendering visually matches the original at all zoom levels. **(paused 2026-12-06 at "good enough for the slice", see "Current priority": plan in `docs/M6_MAP.md`; steps 1–2 done: crate `map`, flat political map in a window; step 4
done: crate `dds`; step 5 first version: terrain view; step 6 border lines, strait crossings and the demilitarised pulse done; the remaining polish is listed there under "Deferred")** |
| M7 | UI from data | `.gui`/`.gfx` interpreter drives the real interface; hand-written windows removed. |
| M8 | Playable slice | A 1936 start where the player can move units, fight, produce and research, faster than the original on the same machine. **(in progress, plan in `docs/M8_SLICE.md`: combat, movement (O5), research and production (O8), occupation (O9) measured; first interface and benchmark 2026-12-11)** |
| M9 | Saves & multiplayer | Command-log replays, snapshots, deterministic lockstep. |
| M10 | Mods | Load order, `replace_path`, popular mods start. |

## Current priority (decided 2026-12-06)

**Playable slice first, polish later.** The map is good enough to play on, so M6 is paused and the work goes to M8:

1. Land combat (M4): accuracy tuning was closed after O4 (2026-12-01, `docs/CANON.md`); wire the existing combat
   into the slice rather than tune it further. **Done 2026-12-07** (`docs/M8_SLICE.md`).
2. Movement of units, production and research, each checked against the oracle to a documented tolerance.
   Movement: first version done 2026-12-07, measured by oracle O5 on 2026-12-10. Research and production: first
   versions 2026-12-10, core measured by oracle O8.
3. Only the parts of M5 (script) the slice needs.
4. A minimal interface (not M7). First version 2026-12-11: the game runs in the window, with orders, research
   and production panels (`docs/M8_SLICE.md`, "How to see it").
5. The benchmark: the same scenario over a long span of in-game time, ours against the original on the same machine.
   First run 2026-12-11 (`docs/PROFILING.md`, "Ours: the same January"): January 1936 in 0.16 ms an hour against the
   original's 21.1, but with a small part of the game modelled, so not yet a like-for-like comparison.

Visual polish (the rest of M6, see `docs/M6_MAP.md`, "Deferred") resumes once the skeleton plays. Known differences
stay recorded; nothing is invented to save time.

## Suggested order for a first showable result

The table is numbered by dependency, but a demo does not need every milestone. The shortest path to something worth
showing is a vertical slice: **M4.5, then M6 (map), then only the parts of M5 (script) the slice needs, then M8**,
with a benchmark that runs the same scenario for a long span of in-game time and records tick time against date.
M7 (full `.gui` interpreter) is deliberately later: a minimal interface is enough for the slice. M9 and M10 follow.

Performance claims are made only after profiling the original to find where it spends its time (M4.5).
