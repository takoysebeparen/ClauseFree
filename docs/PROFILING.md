# Where the original spends its time (milestone M4.5)

This is the report milestone M4.5 asks for: where *Hearts of Iron IV* spends its time, and what grows as in-game
time passes. Everything here is measured from outside (the game's own documented console timers, operating-system
counters, file timestamps); how to repeat each measurement is in `oracle/README.md`, scenario P1. The game's timing
files name the blocks they measure; those names are quoted only as labels for where time goes.

**State: 1936 to early 1944 measured (P1b, 2026-12-01), on one machine, in one AI-only run.** The answers: the time
per in-game month at full speed roughly triples from 1936 to 1943; the simulation tick grows 3.6 times; units, supply
and the AI make up two thirds of that growth; and the game's speed is limited by one thread that is busy 90–97% of
the time from the first year on, while about four more cores share the rest of the work. The causes behind each
system's growth are not visible from outside and are not claimed.

## P1a: January 1936 (2026-12-01)

Setup: game 1.20.1.0, revision `0fd124c5`; AMD Ryzen 5 3600 (6 cores, 12 threads), Windows 11; no mods; Germany
played, nothing done by the player, speed 5; 1936-01-01 12:00 to 1936-01-31 04:00 (712 in-game hours). Graphics
settings not recorded. Raw files: `timer_dump_82ed58d7-….txt`, `gametimer_20261201_135722.tsv`, `profiler.log` in the
maintainer's `logs/` folder (not in the repository; the profile alone is 21 MB).

### How fast

| Source | Hour | Day | Week |
|---|---|---|---|
| `gamestate_timer` (wall seconds per in-game unit) | 0.033 s (711 hours) | 0.780 s (29 days) | 5.47 s (3 weeks) |
| `timer` / `timer_dump`, `FULL_TICK` (simulation only) | 21.1 ms mean, 20 ms median, 220 ms max | 46 ms (daily part) | 1 ms (weekly part) |

At speed 5 one in-game day took 0.78 s of wall time, a month about 23.5 s. The simulation tick itself (`FULL_TICK`)
was about 21 of the 33 ms of each in-game hour. **Unknown:** what the remaining ~12 ms per hour are (drawing,
interface, waiting for the speed limit, or something else); the files do not say.

Cross-checks that hold: the systems in `timer_dump` add up to `FULL_TICK` (14 929 of 14 995 ms); the profiler's
`gamestate.hourly` total (14 984 ms over 712 calls) equals the `FULL_TICK` total; the profiler's `gamestate.daily`
(1 365 ms over 30 days, 45.5 ms a day) agrees with `timer`'s daily average of 46 ms.

### Which systems (share of `FULL_TICK`, whole month)

| System (`timer_dump` column) | ms in the month | Share |
|---|---|---|
| `SUPPLY` | 4 380 | 29.2% |
| `COUNTRIES_PARALLEL` | 2 798 | 18.7% |
| `AI_ACTORS` | 1 912 | 12.8% |
| `UNITS` | 1 811 | 12.1% |
| `MISC` | 1 396 | 9.3% |
| `COUNTRIES_SERIAL` | 1 191 | 7.9% |
| `STRATEGIC_AIR` | 712 | 4.7% |
| `STRATEGIC_NAVY` | 654 | 4.4% |
| `WEATHER` | 71 | 0.5% |
| `COMBAT` | 3 | 0.0% (peace) |
| `STATES_PARALLEL`, `STATES_SERIAL` | 0 | 0% |

The share was steady across the month (21.6, 19.8, 22.4, 20.5 ms per hour by week). The first in-game hours were
slower (65 to 220 ms); the hour that starts a new day averaged 24.5 ms against 20.9 for the others.

### Threads (from the game's profiler)

- The AI already runs in parallel: the profiler's `ai_update` section ran on 11 threads, and its named children add
  up to 15.5 s of work done in 1.95 s of wall time (about 8 times).
- `country.post_daily_parallel` (12 threads): named children add up to 1.49 s of work in 0.25 s of wall time.
  `country.daily_parallel` and `state.daily_parallel` are also marked with 12 threads, but are small (0.19 s and
  0.005 s wall in the month).
- The `gamestate.hourly` section is marked with 12 threads too; one of its children is called `hourly_parallel`
  (2.75 s in the month). How much of the hourly tick actually runs in parallel the profile does not say.
- The profiler names only 70% of `gamestate.hourly`; about 4.4 s of the month's 15 s is in no named child.
  `SUPPLY` in `timer_dump` is 4.4 s. That the unnamed part is supply is a **hypothesis** from matching totals; the
  profile does not show supply anywhere, and whether supply runs on one thread or several is **not known**.
- The process's per-thread CPU load was not sampled in P1a; P1b does that with `oracle/tools/profile_sampler.ps1`.

### What this does and does not say

- In early 1936 the original is not slow on this machine: 0.78 s per day at speed 5.
- Supply, the country updates, the AI and units take about 70% of the simulation tick at the start of the game.
  Whether these are what grows over the years is exactly what P1b measures; peace-time 1936 says nothing about
  combat cost, which was zero.
- The original is not purely single-threaded: the AI and parts of the country updates run on many threads. The
  claim to test is narrower: which parts stay serial, and whether they grow.

## P1b: 1936 to early 1944 (2026-12-01)

Setup as P1a (revision `0fd124c5`, Ryzen 5 3600, 6 cores / 12 threads, 15.9 GB RAM, Windows 11, no mods), but in
`observe` mode (every country run by the AI, nobody playing), speed 5, from 1 January 1936. The yearly console steps
were typed by `oracle/tools/p1b_autopilot.ps1` (`oracle/README.md`, P1b); `oracle/tools/profile_sampler.ps1` sampled
the process every 5 s. A power cut ended the run in February 1944 (the last autosave was 1 February) after 3 836 s
(64 minutes) of wall time.

What was kept (folder `profile_P1b`, not in the repository): eight `timer_dump` files, one per in-game year from
1936-01-01 13:00 to 1944-01-02 16:00, **contiguous** (each starts the hour after the previous one ends: the autopilot
pauses the game around `timer_dump` and `timer_restart`); nine January profiles (1936 to 1944); 97 monthly autosave
times; process and per-thread CPU samples. Lost: the `gamestate_timer` file (written only by `gamestate_timer off`,
which the cut prevented), the timer rows from 2 January 1944 on, and the last sample (the cut left NUL bytes at the
end of `samples.csv` and `threads.csv`; `profile_summary.py` now skips such lines).

### How the time per month grows

| Year | Wall s per month | `FULL_TICK` ms per hour | Simulation s per month | Share of wall | Cores busy | Busiest thread busy | Autosave size (January) | Private memory (end of year) |
|---|---|---|---|---|---|---|---|---|
| 1936 | 21.9 | 18.4 | 13.5 | 0.61 | 5.05 | 0.91 | 39 MB (February) | 7.9 GB |
| 1937 | 24.2 | 20.9 | 15.2 | 0.63 | 4.90 | 0.90 | 41 MB | 8.0 GB |
| 1938 | 26.0 | 22.5 | 16.5 | 0.63 | 4.97 | 0.91 | 43 MB | 8.1 GB |
| 1939 | 27.8 | 24.2 | 17.7 | 0.63 | 5.02 | 0.96 | 44 MB | 8.2 GB |
| 1940 | 33.4 | 29.5 | 21.6 | 0.65 | 4.69 | 0.96 | 48 MB | 8.4 GB |
| 1941 | 42.4 | 38.0 | 27.7 | 0.65 | 4.54 | 0.97 | 54 MB | 8.4 GB |
| 1942 | 55.7 | 55.0 | 40.2 | 0.72 | 4.62 | 0.97 | 60 MB | 8.6 GB |
| 1943 | 64.3 | 66.0 | 48.2 | 0.75 | 4.86 | 0.96 | 67 MB | 8.8 GB |

How the columns are made: wall seconds between two monthly autosaves, Januaries left out (the profiler ran in every
January and the autopilot paused the game for a few seconds; January took 5 to 15 s longer than its neighbours), to
the 5 s resolution of the sampler. `FULL_TICK` is the mean over all in-game hours of the year in `timer_dump`;
"simulation s per month" is that times 730 hours. "Cores busy" is the process's CPU seconds over wall seconds.
"Busiest thread busy" is the CPU seconds of the single busiest thread over wall seconds; it was the same thread all
run, and the second busiest was at 0.40–0.46. Memory is the process's private bytes; its working set fell from
about 4.8 GB to 3.3–3.6 GB in 1941 and stayed there, not explained (possibly Windows trimming a 16 GB machine).

- From 1936 to 1943 a month at full speed went from about 22 s to 64 s (×2.9), the simulation tick from 18.4 to
  66.0 ms per in-game hour (×3.6). The growth is slow until 1939 and fast from 1940.
- The median hour went from 18 to 62 ms; the slowest 1% of hours from 29 to 140 ms. Single hours of 0.5 to 3.7 s
  occur in every year (`timer_dump` maximum), rare enough not to move the means.
- The simulation tick is 61% of the wall time in 1936 and 75% in 1943. The rest (8 s a month in 1936, 16 s in 1943)
  is outside `FULL_TICK`; what it is (drawing, interface, writing the growing autosave, waiting) is **not known**.

### Which systems grow (`timer_dump`, ms per in-game hour)

| System | 1936 | 1943 | Growth | Share of the growth |
|---|---|---|---|---|
| `UNITS` | 2.18 | 14.34 | ×6.6 | 25.5% |
| `SUPPLY` | 5.97 | 16.26 | ×2.7 | 21.6% |
| `AI_ACTORS` | 1.90 | 11.69 | ×6.1 | 20.6% |
| `MISC` | 1.39 | 7.09 | ×5.1 | 12.0% |
| `COMBAT` | 0.45 | 3.28 | ×7.2 | 5.9% |
| `COUNTRIES_PARALLEL` | 2.89 | 5.63 | ×1.9 | 5.8% |
| `COUNTRIES_SERIAL` | 1.18 | 3.83 | ×3.3 | 5.6% |
| `STRATEGIC_AIR` | 1.00 | 1.96 | ×2.0 | 2.0% |
| `STRATEGIC_NAVY` | 0.55 | 1.41 | ×2.6 | 1.8% |
| `FULL_TICK` | 18.43 | 66.04 | ×3.6 | 100% |

Year by year (ms per hour, 1936 to 1943): `UNITS` 2.2, 2.8, 3.3, 3.9, 5.3, 7.7, 9.9, 14.3; `SUPPLY` 6.0, 6.3, 7.1,
7.1, 8.1, 9.4, 12.8, 16.3; `AI_ACTORS` 1.9, 2.2, 2.5, 2.9, 4.5, 5.7, 10.2, 11.7. Supply is the largest single system
in every year; units and the AI grow fastest.

### Inside the tick (January profiles, ms per in-game hour)

| Block of the game's profiler | Jan 1937 | Jan 1940 | Jan 1943 | Jan 1944 |
|---|---|---|---|---|
| `gamestate.hourly` (wall) | 21.9 | 30.8 | 68.6 | 82.7 |
| — `hourlyUpdateUnits` | 2.4 | 4.6 | 14.6 | 20.3 |
| — no named child (wall minus named children) | 6.2 | 10.1 | 20.7 | 30.5 |
| — `ai_update` (wall; 11 threads) | 2.9 | 4.3 | 10.8 | 10.9 |
| — `hourly_parallel` | 3.8 | 4.2 | 5.9 | 7.3 |
| — `HourlyCountryComponentUpdate` | 1.5 | 2.0 | 4.2 | 4.7 |
| — `Gain_XP_for_Traits` (varies) | 1.2 | 1.5 | 6.3 | 2.5 |
| `ai_update` work summed over its threads | 22.3 | 25.1 | 51.9 | 57.3 |
| `gamestate.daily` (wall, per hour) | 2.2 | 2.7 | 5.7 | 6.9 |
| `interface.tick` (wall, per hour) | 0.5 | 0.7 | 1.5 | 1.8 |

(Jan 1936 is left out: that profile also holds the time before the game was unpaused.)

- `hourlyUpdateUnits` grows ×8 from January 1937 to January 1944 and is the largest named block by 1943; it matches
  `UNITS` in `timer_dump` (14.6 in January 1943 against 14.3 for the year).
- The part of `gamestate.hourly` with no named child grows ×5 (6.2 to 30.5 ms). In P1a its size matched `SUPPLY`; by
  1943 it is larger than `SUPPLY` (20.7 against 16.3), so it holds supply and something else, or it is not supply at
  all. Which is **not known**.
- The AI runs on 11 threads and does about five times its wall time in work (57 ms of work in 11 ms of wall per hour
  in January 1944), so it is already parallel; its wall time still counts inside the hourly tick.

### Per-core load

The process kept about 4.5 to 5 cores of 12 busy in every year, but one thread was busy 90–97% of the wall time
from 1936 to 1944 and the next busiest about 40–46%. At speed 5 the game runs as fast as it can, so the busiest
thread is what sets the pace: the work on it grows with the date, and the other cores do not take it over. Which
work runs on that thread the counters do not say; that it is the thread running the hourly tick is a **hypothesis**
(the tick is 61–75% of wall time and the thread is busy 90–97%).

### What this does and does not say

The top causes of the slowdown, measured as time added per in-game hour from 1936 to 1943 in this run:

1. Units (`UNITS`, `hourlyUpdateUnits`): +12.2 ms, ×6.6.
2. Supply (`SUPPLY`): +10.3 ms, ×2.7; the largest system all along.
3. The AI (`AI_ACTORS`, `ai_update`): +9.8 ms, ×6.1, although already spread over 11 threads.
4. Everything else in the tick (`MISC`, combat, countries, air, navy): +15.7 ms together.
5. Outside the tick: +8 s per month of wall time, not identified.

And the shape of the problem: a single thread busy almost all the time, with the parallel parts (AI, country
updates) waited for inside it.

Limits: one run, one machine, AI only, one random history (other runs will differ, especially in when the war
widens); speed 5, so the numbers are "as fast as possible", not what a player at lower speed feels; observe mode
draws the same map as normal play but the camera stayed still. Nothing here says **why** a system grows (more units,
more wars, more supply lines are plausible and not measured); counting units and wars per year would need data from
the saves, which this run did not read.

What ClauseFree's design aims at (goals, not results; nothing of ours has been measured against this): the
simulation runs headless in deterministic stages that may use many threads (`sim`, milestone M3), so the hourly work
on units and supply is meant to be split into independent parts instead of sitting on one thread; drawing is
separate from the simulation. Whether units and supply split well is open until our own versions exist and are
measured on the same scenario (`docs/ROADMAP.md`: a long-span benchmark recording tick time against date).

## Ours: the same January (2026-12-11)

Setup: the same machine (AMD Ryzen 5 3600, Windows 11), installed game `0fd124c5` with all DLC as data, ClauseFree at
commit `11a445c` plus `crates/sim/examples/bench.rs`, release build; headless (no window). The 1936 start with the
slice's systems (movement, land combat, organisation, research, production) run hour by hour from 1 January 12:00
to 31 January 04:00 (712 hours, as P1a), each hour timed with the wall clock of the process. Three runs of each
scenario gave the same state hashes and times within 2%:

| Scenario | Mean per hour | Median | 99% | Max | Per day | Month |
|---|---|---|---|---|---|---|
| `idle` (nobody orders anything, as P1a) | 0.157 ms | 0.145 ms | 0.28 ms | 0.43 ms | 3.8 ms | 0.11 s |
| `war` (Germany attacks Poland with its 6 divisions on the border) | 0.176 ms | 0.164 ms | 0.30 ms | 0.36 ms | 4.2 ms | 0.13 s |
| `march` (902 divisions sent across their countries at once, up to 794 moving) | 0.388 ms | 0.165 ms | 3.9 ms | 34 ms | 9.3 ms | 0.28 s |

The 34 ms hour of `march` is the hour the 902 orders find their paths.

What this does and does not say:

- The original's simulation tick in the same month was 21.1 ms an hour (P1a, `FULL_TICK`); ours is 0.16 ms. **This is
  not a like-for-like result.** We model a small part of the game: no supply (29% of the original's tick), no country
  updates (27%), no AI (13%), no air, navy or weather, no politics or events; the original's units part (`UNITS`,
  12%) is the nearest to what we run, 2.5 ms an hour against our 0.16. Nothing here shows that ClauseFree will be
  faster once those systems exist; it shows only that what exists costs little.
- The original's AI moves divisions all month; ours has no AI, so `idle` moves nothing. `march` is our own stress
  case, not a measurement of the original.
- The window (`clausefree`) adds drawing and, at each conquest, about 1.2 s to repaint the map (not in these numbers).
- Run: `cargo run --release -p sim --example bench -- idle|war|march [hours]`.

## Next

- 1944 to 1946 were not measured (power cut). A second run would also show how much two AI histories differ.
- Counting what grows (divisions, wars, supply nodes in use) per year would turn the "which system" answer into a
  "why" answer; it needs reading the saves (black box), not done.
