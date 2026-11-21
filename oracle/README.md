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
   Write the path with **forward slashes** (`path="C:/Users/<you>/Documents/Paradox Interactive/Hearts of Iron
   IV/mod/clausefree_oracle"`): the game's parser treats `\` as an escape character, and with backslashes the
   launcher silently does not list the mod.
3. Restart the launcher, then create a playset that contains only this mod.

The mod only **adds** files (orders of battle under `history/units/`); it changes nothing in the base game.

## Scenarios

| Id | Question | Status |
|----|----------|--------|
| O1 | Leap years; how hours are shown | **done** (no 29 February; midnight is `24:00`, then `1:00` of the next day) |
| O2 | What `combat_analyzer` does and prints | two attempts refused (see below); third attempt to run |
| O3 | Division stats shown by the game for known templates | **done** for Germany's "Infanterie-Division" (`docs/CANON.md`, "Division statistics") |
| O3b | How the division's piercing is averaged | **done**: over all battalions and companies; the designer truncates |

### O2: `combat_analyzer` output

`documentation/console_commands_documentation.md` lists `combat_analyzer <TAG1> <TAG2> <OOB1> <OOB2> [num runs]
[num days]`: "Runs a combat between the 2 OOBs owned by the two TAGs either until done or for the specified number of
days. Using <num runs> the combat will be run multiple times and the averages are printed". It is not marked "not
available in release build". If it works, it is the main instrument of milestone M4: many runs of the same battle,
averaged by the game itself.

Attempts so far (2026-11-22): the command runs in the release build and declares the war itself, but answered
"Failed to start combat, are the oob units not next to eachother?" both when the two divisions stood in one province
and when they stood in two neighbouring provinces of a neutral country (Australia). The guess now is that each side
must stand where it may fight: `CF_ORACLE_INF6_A` stands in province 1891 (Sokoto, British Nigeria) and
`CF_ORACLE_INF6_B` in province 2056 (Niamey, French Niger), neighbouring plains, no river or forts, no rain or snow
in January (sources in the files' comments). So the tags are now **ENG** and **FRA**.

1. Start a 1936 game (any country) with the oracle playset; stay paused.
2. Open the console and run, one at a time:
   - `disable_weather`
   - `combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF6_B`
   - `combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF6_B 10`
   - `combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF6_B 100`
   - `combat_analyzer FRA ENG CF_ORACLE_INF6_B CF_ORACLE_INF6_A 100` (sides swapped: does the first tag attack?)
3. Copy back: everything the console prints (screenshots are fine; the console prints each reply **above** the
   command it answers), and whether the map showed a battle near Niamey.

If it still fails, also try the variant without OOB names in the other order:
`combat_analyzer FRA ENG CF_ORACLE_INF6_A CF_ORACLE_INF6_B` (perhaps OOB1 belongs to TAG2), and check in the outliner
whether divisions "CF Oracle INF6 A/B" exist at all.

What we learn: the output format of a successful run, which side attacks, and the first measured averages
(duration, organisation and manpower losses, wins).

### O3: division stats in the game's interface

1. Start a 1936 game as Germany (GER), stay paused.
2. Open the division designer (recruit and deploy, edit template) for "Infanterie-Division".
3. Screenshot the statistics panel with all values visible (speed, HP, organisation, recovery, recon, suppression,
   weight, supply use, reliability, width, soft/hard attack, air attack, defense, breakthrough, armor, piercing,
   initiative, entrenchment, equipment and manpower).

What we learn: whether our aggregation of battalion stats into division stats (sums, averages, the 40/60 armor rule)
gives the numbers the game shows, and how much the 1936 technologies of Germany change them.

### O3b: piercing average

O3 showed piercing 4.4 for "Infanterie-Division" where the wiki's rule gives 4.4545: either the designer truncates,
or the average is over line battalions only. In a new template of **one infantry battalion and artillery support**
the readings differ: 4.7 (all battalions and companies) or 4.4 (line only). Result (2026-11-22): **4.7**, so the
average includes support companies and the designer truncates; organisation 30.0 confirmed again that support
companies count in its average. All values in `docs/CANON.md`.
