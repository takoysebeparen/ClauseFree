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
   5. oracle O5: **done 2026-12-10** from hourly plain-text saves of AI divisions: progress `speed / 4` an hour,
      carried over; an edge is the sum of `movement_cost / 3` over the 8-connected pixel line, each pixel's terrain
      from `terrain.bmp` (7 of 10 edges exact); no infrastructure penalty seen; the old model was 3 to 5 times too
      slow and is replaced;
   6. state control following province control, so that the political map shows conquests: **done 2026-12-11,
      measured by oracle O9** (`sim::control`): a state goes to whoever controls more than half of its victory
      points, its owner then loses its factories; the map fills each province with its controller's colour;
   7. production and research (step 2 of "Current priority" in `ROADMAP.md`), then the minimal interface and the
      benchmark. **Research: 2026-12-10, measured by oracle O8** (`sim::research`, command `Research`, daily
      system): slots from history, days from `BASE_TECH_COST × research_cost` with the ahead-of-time penalty, saved
      days, prerequisites. CANON: "Research". **Production: 2026-12-10, core measured by oracle O8**
      (`sim::production`, commands `AddProductionLine`, `SetLineFactories`, `RemoveProductionLine`, daily system):
      military factories from state history, lines in order, efficiency per factory, units to a stockpile.
      CANON: "Production". **Starting lines of the orders of battle: 2026-12-10, measured by the O8 start save**
      (145 lines; the game's count per country is matched once the 24 land and air designs we skip are counted),
      with one production day at the start; state owners now also come from the `if` chains and `1936.1.1` blocks
      of the state histories (all 1081 equal the save's), and only countries that own a state get an army: 1204
      divisions (the save has 1218), no more armies for the 26 countries to be released. **Minimal interface:
      2026-12-11** (see "How to see it"). **Benchmark: first run 2026-12-11** (`docs/PROFILING.md`, "Ours: the same
      January"): 0.16 ms a game hour against the original's 21.1 ms, not like for like (no AI, countries). **Supply, first
      stage: 2026-12-11** (`sim::supply`; state supply measured by O10, hub flow an approximation fitted to O11):
      each division gets a supplied fraction and a stored supply (gain measured by O12), nothing uses them yet;
      with it the idle hour costs 2.0 ms on average (daily hub tables 9.5 ms, hourly fractions 1.7 ms); see `docs/CANON.md`, "State supply" and "Supply hub flow
      (partial)".

## How to see it

The window (first version of the minimal interface, 2026-12-11, `crates/app/src/play.rs`) runs the game on the
map:

```
cargo run --release -p app -- --play GER
```

Space pauses or runs (the game starts paused), 1 to 5 set the speed (1, 4, 12, 48 and 168 game hours a second: our
choice), the date is in the window title. Divisions are small squares in their country's colour, one per country and
province. A left click on a province selects your divisions in it (white), a right click sends them to the province
under the cursor, and Ctrl with a right click declares war on that province's controller. Occupied provinces take
the occupier's colour and the country border lines follow (both checked with screenshots before and after a German
attack; repainting the whole map takes about 1.2 s, so the game pauses for that long at each conquest). A red square
under the markers shows each battle, and the window title counts battles and yours. R opens the research
panel (click a slot, then a technology; "stop" empties a slot; about how many days at today's rate) and P the
production panel (lines with "+ factory", "- factory", "close line", and new lines of one factory for any equipment
the known technologies enable); `--panel research|production` opens one at the start. Orders run at the next game
hour, so while paused the panels show the old state. No battle details yet, no AI: other countries do not move.

The headless example declares a war and lets one division attack its neighbour, printing the battle day by day:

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
  slow (an El Salvador brigade with soft attack 9 against defense 60 takes weeks); 12 divisions are left out
  (`World::from_database_reported`: tank or tank destroyer designs the order of battle does not name), and Belgium
  has 2 fewer than the save (15 against our 8 + 5 left out): the two "Force Publique" divisions in the Congo are
  made by the `on_startup` action of `common/on_actions/12_wuw_on_actions.txt` (`create_unit`, with
  Götterdämmerung), which waits for the script VM; tank designs match O6 for light tanks, other archetypes are
  unmeasured.
- Movement: no rivers, supply, weather, attrition, strategic redeployment, naval transport, military access or
  allies; 3 of 10 measured edges are 1 to 3 pixels of terrain off for a reason not found; one division moving at
  0.75 of its speed is unexplained.
- Supply: availability only (supplied fraction per division, hourly); no penalty from it to speed, organisation or combat;
  no naval, allied or air supply, rivers, weather, stored supply or railway throughput; hub flow is an approximation
  (up to 0.2 off); overseas and allied divisions show as short of supply.
- Organisation regain: no supply penalty or modifiers (technology, doctrine, ideas); the edges of the 25%/80% bands
  are guesses.
- Research: no research bonuses of any kind; technologies with an `allow` trigger cannot be chosen; a finished
  technology does not yet change units, equipment or modifiers; our daily count finishes one day after the number
  the research screen shows (which day the game finishes is unmeasured).
- Production: every factory powered (true for all countries in January 1936; energy shortage is not modelled); no
  output, cap or growth modifiers (O8 shows 1.15 to 5.66 a day per factory), resources, consumer goods or civilian
  factories; no designs, so tanks, planes and ships cannot be produced (24 starting lines of designs are skipped);
  produced equipment stays in the stockpile and does not refill divisions.
- Wars have no goals, sides or peace; any command issuer may order any division.
- The political map takes the provinces' controllers, but the app draws it once at the start: it does not run the
  simulation yet. States without victory points follow more than half of their provinces (a guess).
- Speed of the code itself: finding the divisions in a province scans every division (fine for 1204; an index by
  province comes with the benchmark).

## Future work for the slice (where the first version differs from the original, or waits for a measurement)

Each item is marked here so nothing is mistaken for done; the reasons are in `docs/CANON.md`.

**Supply** (the largest open area; stage 1 and the stored-supply gain exist, nothing reads them):
- Penalties from supply (speed `OUT_OF_SUPPLY_SPEED`, organisation regain `OUT_OF_SUPPLY_MORALE`, the organisation cap
  `SUPPLY_ORG_MAX_CAP`, combat `COMBAT_SUPPLY_LACK_*`, attrition `OUT_OF_SUPPLY_ATTRITION`): their maxima are in the
  defines, how they scale with the supplied fraction and the stored hours is **not measured**. Needs O12 part 2 (a war,
  divisions cut off; `docs/CANON.md`, "Stored supply"). Not to be switched on before naval and allied supply exist
  (overseas divisions would starve at the start).
- Naval supply (ports as hubs, convoys), allied supply sharing (needs factions), air supply, rivers as railways and as
  a cost of the flow, weather, motorisation, damaged infrastructure, the railway throughput limit and trains.
- Why a foreign controller at peace did not cut supply in the game (O12), and the 156 hours of stored supply some
  divisions have.
- The hub flow is an approximation (up to 0.2 off, terrain/rivers/railways not separated): more samples isolating one
  effect each (`docs/CANON.md`, "Supply hub flow (partial)").
- Speed: the hourly part does several map lookups per division; an index by province would cut it.

**Interface** (`crates/app/src/play.rs`): the supplied fraction is not shown anywhere yet (a supply map mode or a line in
the division's tooltip needs the app run and looked at, which was not possible without the game test session).

**Battles and units** (unchanged from the list above): equipment losses and reinforcement from the stockpile (a
reinforcement oracle is missing), designs of planes and ships, divisions' technology and doctrine modifiers, the
Congo divisions made by script, combat tactics, width and reserves.

**Countries and the world:** no AI, no factions or peace, no air or naval war, no events or focuses (M5), no diplomacy
beyond declaring war, no strategic redeployment, no weather, no conversion of civilian factories, no energy.
