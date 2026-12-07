# Milestone M8: playable slice

Goal (from `ROADMAP.md`): a 1936 start where the player can move units, fight, produce and research, faster than the
original on the same machine. Priority since 2026-12-06: build the skeleton first, polish later (`CLAUDE.md`,
"Current priority"). This file is the working plan and the list of known differences; facts and guesses are
recorded in `CANON.md`.

## Order of work

1. **Wire the existing land combat into the world** (done 2026-12-07, first version). The one-on-one model of M4
   (`sim::land_combat`) now runs hour by hour (`Fighting::hour`; `battle_with` is a loop over it and gives exactly
   the old results, pinned by `battle_results_are_pinned`). The world holds every country's starting divisions
   (`sim::army`), the wars (`DeclareWar`), who controls each land province, and the battles (`sim::battle`).
   CANON: "Divisions at the start", "Wars", "Battles in the world".
2. **Movement** (done 2026-12-07, first version, not yet measured). Province graph from `provinces.bmp` and
   `adjacencies.csv`, path costs from the wiki's rule (centre to centre on the pixel grid, weighted by terrain),
   hourly progress from speed and defines, `Move` orders, attacks as moves into defended provinces, retreats and
   occupation (`sim::movement`). CANON: "Land movement".
3. **Next, in this order:**
   1. orders of battle chosen by script (`if = { limit = { has_dlc = ... } set_oob = ... }`): without them 29
      countries, all the majors but the USA among them, start with no army. Needs the smallest part of M5: the
      `if`/`limit` shape and the `has_dlc` trigger against the installed DLC;
   2. organisation lost while moving and regained at rest (defines `HOURLY_ORG_MOVEMENT_IMPACT`, `INFRA_ORG_IMPACT`,
      sub-unit `default_morale`; wiki "Organization" to read first). Without regain a beaten division stays at 0
      organisation for good;
   3. oracle O5: how long an infantry division takes to cross known provinces (plains, forest, a diagonal, low
      infrastructure, an attack), to test the movement guesses and the unknown `LAND_SPEED_MODIFIER`;
   4. state control following province control, so that the political map shows conquests;
   5. production and research (step 2 of "Current priority" in `ROADMAP.md`), then the minimal interface and the
      benchmark.

## How to see it

There is no interface for orders yet. The headless example declares a war and lets one division attack its
neighbour, printing the battle day by day:

```
cargo run --release -p sim --example skirmish -- [ATTACKER DEFENDER] [days] [seed]
```

Without tags it takes the first division (by id) next to a defended province of another country; with the base
game's 1936 start that is El Salvador attacking Guatemala.

## Known differences (first version)

Each is a deliberate simplification or a guess, recorded in `CANON.md`; none is tuned.

- Battles: one pair of divisions fights at a time; no width, reserves, targeting, combat tactics, rivers, forts,
  entrenchment, planning, air or supply. Divisions that cannot retreat are destroyed.
- Divisions: stats without technology, doctrine or country modifiers, so battles between small 1936 divisions are
  slow (an El Salvador brigade with soft attack 9 against defense 60 takes weeks); 29 countries start without an
  army (above); 38 divisions are left out (`World::from_database_reported`).
- Movement: no organisation loss or regain, rivers, supply, weather, attrition, strategic redeployment, naval
  transport, military access or allies; the speed scale is unmeasured.
- Wars have no goals, sides or peace; any command issuer may order any division.
- The political map still colours states by their starting controller.
- Speed of the code itself: finding the divisions in a province scans every division (fine for 634; an index by
  province comes with the benchmark).
