# Where the original spends its time (milestone M4.5)

This is the report milestone M4.5 asks for: where *Hearts of Iron IV* spends its time, and what grows as in-game
time passes. Everything here is measured from outside (the game's own documented console timers, operating-system
counters, file timestamps); how to repeat each measurement is in `oracle/README.md`, scenario P1. The game's timing
files name the blocks they measure; those names are quoted only as labels for where time goes.

**State: one month of early 1936 measured (P1a).** That shows what the game does when it is still fast. The question
that matters, what grows by 1940 and later, needs the long run P1b. No claim about the causes of slowdown is made
before it.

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

## Next

P1b (`oracle/README.md`): 1936 to as late as possible in `observe` mode, with `timer_dump` per in-game year, a
one-month profile each January, and the sampler running. Then this report gets a per-year table and a list of the top
causes, with which of them our architecture avoids by design.
