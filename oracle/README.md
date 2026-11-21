# Oracle scenarios

Facts that are not written in the game's files are measured by watching the original game (see
`docs/ARCHITECTURE.md`, section 8, and the clean-room rules in `CONTRIBUTING.md`). This folder holds the scenarios:
what to set up, what to run, and what to copy back. Each result is recorded in `docs/CANON.md` with the game revision.

## Ground rules for every run

- Note the game version and revision from `hoi4_rev.txt` in the game folder (current reference: 1.20.0.0, `8873ec77`).
- Use a playset with **no mods except `mods/clausefree_oracle`** (see below). Other mods change the numbers.
- Single player, **not Ironman** (the console is disabled in Ironman).
- Copy results as text where possible (console output, `logs/game.log`); screenshots are fine for UI numbers.

### Installing the oracle mod

1. Copy `mods/clausefree_oracle` to `Documents/Paradox Interactive/Hearts of Iron IV/mod/clausefree_oracle`.
2. Next to it create `Documents/Paradox Interactive/Hearts of Iron IV/mod/clausefree_oracle.mod` with the content of
   `mods/clausefree_oracle/descriptor.mod` plus one line `path="<full path to that clausefree_oracle folder>"`.
3. In the launcher, create a playset that contains only this mod.

The mod only **adds** files (orders of battle under `history/units/`); it changes nothing in the base game.

## Scenarios

| Id | Question | Status |
|----|----------|--------|
| O1 | Leap years; how hours are shown | **done** (no 29 February; midnight is `24:00`, then `1:00` of the next day) |
| O2 | What `combat_analyzer` does and prints | to run |
| O3 | Division stats shown by the game for known templates | to run |

### O2: `combat_analyzer` output

`documentation/console_commands_documentation.md` lists `combat_analyzer <TAG1> <TAG2> <OOB1> <OOB2> [num runs]
[num days]`: "Runs a combat between the 2 OOBs owned by the two TAGs either until done or for the specified number of
days. Using <num runs> the combat will be run multiple times and the averages are printed". It is not marked "not
available in release build". If it works, it is the main instrument of milestone M4: many runs of the same battle,
averaged by the game itself.

1. Start a 1936 game (any country) with the oracle playset; stay paused.
2. Open the console and run, one at a time:
   - `combat_analyzer GER FRA CF_ORACLE_INF6 CF_ORACLE_INF6`
   - `combat_analyzer GER FRA CF_ORACLE_INF6 CF_ORACLE_INF6 10`
   - `combat_analyzer GER FRA CF_ORACLE_INF6 CF_ORACLE_INF6 10 2`
3. Copy back: everything the console prints, and the new lines at the end of
   `Documents/Paradox Interactive/Hearts of Iron IV/logs/game.log` (and `error.log` if it grew).

What we learn: whether the command runs in the release build, its output format, which side attacks, whether the
province (`location = 12`, plains) matters, and the first measured averages (duration, losses).

### O3: division stats in the game's interface

1. Start a 1936 game as Germany (GER), stay paused.
2. Open the division designer (recruit and deploy, edit template) for "Infanterie-Division".
3. Screenshot the statistics panel with all values visible (speed, HP, organisation, recovery, recon, suppression,
   weight, supply use, reliability, width, soft/hard attack, air attack, defense, breakthrough, armor, piercing,
   initiative, entrenchment, equipment and manpower).

What we learn: whether our aggregation of battalion stats into division stats (sums, averages, the 40/60 armor rule)
gives the numbers the game shows, and how much the 1936 technologies of Germany change them.
