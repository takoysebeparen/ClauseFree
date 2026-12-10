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
   1. orders of battle chosen by script (`if = { limit = { has_dlc = ... } set_oob = ... }`): **done 2026-12-07**
      (`CountryHistory::start_oob`, DLC names from the `.dlc` descriptors); 1322 divisions instead of 634;
   2. technologies set inside the same `if` blocks: **done 2026-12-07** (`CountryHistory::start`); 1348 divisions,
      73 left out;
   3. equipment designs (`create_equipment_variant` with modules and upgrades): **first version 2026-12-07**
      (`sim::design`), 1378 divisions, 43 left out; **arithmetic measured by oracle O6 on 2026-12-09** (shares on the
      sum, the design team's organization bonus; also division speed from `transport` and HP from reliability);
   4. organisation regained at rest and while marching: **done and measured 2026-12-09** by oracle O7
      (`sim::organisation`): `recovery × (1 + infrastructure + reliability + moving + low/high)`, from the game's
      "Hourly Recovery" tooltip and hourly readings; `HOURLY_ORG_MOVEMENT_IMPACT` lowers the regain by 20%, it does
      not remove organisation. Divisions now carry their recovery rate and average reliability (checked against
      O3, O3b and O6);
   5. oracle O5: how long an infantry division takes to cross known provinces (plains, forest, a diagonal, low
      infrastructure, an attack), to test the movement guesses and the unknown `LAND_SPEED_MODIFIER`;
   6. state control following province control, so that the political map shows conquests;
   7. production and research (step 2 of "Current priority" in `ROADMAP.md`), then the minimal interface and the
      benchmark. **Research: first version 2026-12-10, not yet measured** (`sim::research`, command `Research`, daily
      system): slots from history, days from `BASE_TECH_COST × research_cost` with the ahead-of-time penalty, saved
      days, prerequisites. CANON: "Research". **Production: first version 2026-12-10, not yet measured**
      (`sim::production`, commands `AddProductionLine`, `SetLineFactories`, `RemoveProductionLine`, daily system):
      military factories from state history, lines in order, efficiency per factory, units to a stockpile.
      CANON: "Production".

## How to see it

There is no interface for orders yet. The headless example declares a war and lets one division attack its
neighbour, printing the battle day by day:

```
cargo run --release -p sim --example skirmish -- [ATTACKER DEFENDER] [days] [seed]
```

Without tags it takes the first division (by id) next to a defended province of another country; with the 1936
start and all DLC that is Afar attacking Ethiopia.

## Known differences (first version)

Each is a deliberate simplification or a guess, recorded in `CANON.md`; none is tuned.

- Battles: one pair of divisions fights at a time; no width, reserves, targeting, combat tactics, rivers, forts,
  entrenchment, planning, air or supply. Divisions that cannot retreat are destroyed.
- Divisions: stats without technology, doctrine or country modifiers, so battles between small 1936 divisions are
  slow (an El Salvador brigade with soft attack 9 against defense 60 takes weeks); 43 divisions are left out
  (`World::from_database_reported`); tank designs match O6 for light tanks, other archetypes are unmeasured.
- Movement: no rivers, supply, weather, attrition, strategic redeployment, naval transport, military access or
  allies; the speed scale is unmeasured.
- Organisation regain: no supply penalty or modifiers (technology, doctrine, ideas); the edges of the 25%/80% bands
  are guesses.
- Research: no research bonuses of any kind; technologies with an `allow` trigger cannot be chosen; a finished
  technology does not yet change units, equipment or modifiers; the numbers are from defines and the wiki, not
  measured.
- Production: every factory at the unpowered speed (the energy rules are unknown); no modifiers, resources,
  consumer goods or civilian factories; no designs, so tanks, planes and ships cannot be produced; produced
  equipment stays in the stockpile and does not refill divisions.
- Wars have no goals, sides or peace; any command issuer may order any division.
- The political map still colours states by their starting controller.
- Speed of the code itself: finding the divisions in a province scans every division (fine for 1378; an index by
  province comes with the benchmark).
