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
| O2 | What `combat_analyzer` does and prints | **done** (third attempt; results in `docs/CANON.md`, "Land combat resolution") |
| O2b | How much the 100-run means vary between batches | **done** (`docs/CANON.md`: one battle varies by about 21 h) |
| O2c | Losses after a fixed number of days (damage rate, night) | **does not work**: with a day limit nothing is printed |
| O2d | The same battle with divisions of 1, 2, 3 and 6 battalions | **done** (`docs/CANON.md`); INF1 hints at an 84-day limit |
| O2e | Divisions of different sizes (INF6 against INF2, both ways) | **done** (`docs/CANON.md`): damage taken does not depend on the target's size |
| O2f | One side at half equipment (`start_equipment_factor = 0.5`) | **done**: output about linear in strength; equipment loss follows equipment share |
| O2g | The battle screen of `combat_analyzer`: night, tactics | **done**: experience −25%, tactics add and multiply attack; no night shown |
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

Result (2026-11-22): it worked. TAG1 attacks, the defender won all runs, about 27.5 days per battle; the full table is
in `docs/CANON.md`, "Land combat resolution".

### O2b: spread of the means

`combat_analyzer` prints only means. To know how close our means must be, we need to know how much the game's own
means move from one batch to the next.

1. Same setup as O2 (oracle playset, 1936, paused, `disable_weather`).
2. Run `combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF6_B 100` **five times**, then
   `combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF6_B 1000` once.
3. Screenshot the console (scroll if needed).

What we learn: the batch-to-batch spread of every number (organisation, manpower, equipment, duration), which sets the
tolerance for comparing with our simulation; the 1000-run batch gives the most precise reference means.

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

### O2c: losses after a fixed number of days (does not work)

`combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF6_B 1000 <days>` for 1, 2, 5 and 10 days, and `... 1 1` with
the game running one in-game day, printed nothing, not even the echo of the command (2026-11-22). The day limit is
not usable; O2d replaces it.

### O2d: division sizes

The same battle with smaller divisions. Fewer battalions mean fewer attacks and defenses per hour, so rounding,
night and the stopping rule change the result in different ways for each size; `crates/sim/tests/land_combat.rs`
prints our prediction for each.

1. Same setup as O2 (oracle playset, new 1936 game, paused, `disable_weather`). The mod now has the OOBs
   `CF_ORACLE_INF1_A/B`, `CF_ORACLE_INF2_A/B`, `CF_ORACLE_INF3_A/B` next to `CF_ORACLE_INF6_A/B`.
2. Run, one at a time:
   - `combat_analyzer ENG FRA CF_ORACLE_INF3_A CF_ORACLE_INF3_B 1000`
   - `combat_analyzer ENG FRA CF_ORACLE_INF2_A CF_ORACLE_INF2_B 1000`
   - `combat_analyzer ENG FRA CF_ORACLE_INF1_A CF_ORACLE_INF1_B 1000`
3. Screenshot the console.

What we learn: duration and losses as a function of size. Each hypothesis (no night, night of some length,
random or ordinary rounding, stopping before zero organisation) predicts a different curve.

### O2e: different sizes

Sweeping variants against O2d (`docs/CANON.md`) showed the original's attacker output grows faster than strength and
its damage taken shrinks with the target's size. A battle between **different** sizes tells whose size matters: the
firing side's or the target's.

1. Same setup as O2 (oracle playset, new 1936 game, paused, `disable_weather`).
2. Run, one at a time:
   - `combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF2_B 1000` (big attacks small)
   - `combat_analyzer ENG FRA CF_ORACLE_INF2_A CF_ORACLE_INF6_B 1000` (small attacks big)
3. Screenshot the console after each.

### O2f: half equipment

`CF_ORACLE_INF6H_A/B` are INF6 with `start_equipment_factor = 0.5`: same battalions, half the strength.

1. Same setup as O2.
2. Run, one at a time:
   - `combat_analyzer ENG FRA CF_ORACLE_INF6H_A CF_ORACLE_INF6_B 1000` (weak attacker)
   - `combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF6H_B 1000` (weak defender)
3. Screenshot the console after each.

What we learn: with the battalion count fixed, how strength alone changes the damage a division deals and takes.

### O2g: the battle screen

O2c showed that with a day limit `combat_analyzer` puts a real battle on the map near Niamey. Its screen shows what
the game applies.

1. Same setup as O2, game paused, speed 1.
2. Run `combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF6_B 1 30`.
3. Click the battle icon on the Sokoto/Niamey border; screenshot the battle window with the tactic names of both sides
   and the phase. Hover over each side's attack value and screenshot the tooltip (the list of modifiers).
4. Unpause at speed 1. Screenshot the window and the tooltip again at about 14:00 and at about 2:00 (the clock is top
   right); note whether the map is dark around Niamey and whether a "night" line appears in the tooltip.
5. Screenshot again each time the tactic names change (they should change every 12 hours).
