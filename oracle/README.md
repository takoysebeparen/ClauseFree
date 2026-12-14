# Oracle scenarios

Facts that are not written in the game's files are measured by watching the original game (see
`docs/ARCHITECTURE.md`, section 8, and the clean-room rules in `CONTRIBUTING.md`). This folder holds the scenarios:
what to set up, what to run, and what to copy back. Each result is recorded in `docs/CANON.md` with the game revision.

## Ground rules for every run

- Note the game version and revision from `hoi4_rev.txt` in the game folder (current reference: 1.20.1.0, `0fd124c5`; scenarios up to O2j were measured on 1.20.0.0, `8873ec77`).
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

When a scenario adds new files, copy them **before** starting the game: the game lists mod files at startup and does
not see files added while it runs. A missing OOB makes `combat_analyzer` answer "Failed to start combat, are the oob
units not next to eachother?" or crash the game; `logs/error.log` then says `Could not open file:
history/units/<name>.txt, error: not found` (observed 2026-11-30).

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
| O2h | Does a division gain experience during a long battle, and when does "experience −25%" go away? | **first run 2026-11-29**: yes, both sides between 481 h and 732 h; exact hour open (O2h2) |
| O2h2 | The exact hour each side becomes trained, for equal (INF2–INF2) and unequal (INF6–INF2) divisions | **done**: both sides at exactly 28 Jan 19:00 (hour 655) in both battles; size does not matter |
| O2i | Does a division's experience raise the damage of its attacks (trained INF6 against green INF6, both ways)? | **done 2026-11-30**: yes; trained attacker 988 h, defender loses 41.19 (both predictions refuted); trained defender 451 h, 14.17 (as predicted) |
| O2j | Does experience gained in battle raise the attacker's damage? Does the trained attacker's extra resistance grow with its level? | **done 2026-12-01**: gained experience does not raise the attacker's damage; breakthrough tooltip normal (18.0); experienced sides stronger than the model |
| O4 | Terrain and river penalties on the attacker: attack only, or also breakthrough? | **done 2026-12-01**: tooltips show both on attack and breakthrough, multiplied; the defender's loss follows the attack factor; duration barely moves with terrain, −7% with a river (not explained) |
| O4b | Desert control (new pair) and plains again on `0fd124c5` | **done 2026-12-01**: both 662 h, defender 20.81 / 20.78, same as O2 |
| O7 | Organisation regained at rest and while marching | **done 2026-12-09**: `recovery × (1 + infrastructure + reliability + moving + low/high)`, from the game's "Hourly Recovery" tooltip and hourly readings; marching only lowers the regain |
| O5 | Land movement: how far a division gets each hour and how long an edge is | **done 2026-12-10** from hourly plain-text saves: progress `speed / 4` an hour, carried over; edge = sum of `movement_cost / 3` over the 8-connected pixel line with `terrain.bmp` terrain (7 of 10 edges exact); no infrastructure penalty seen |
| O8 | Research and production: points, ahead-of-time days, line output and efficiency | **done 2026-12-10** from the research screen and daily plain-text saves: points `110 × cost`, the wiki's shrinking penalty to the day (we count one day more); powered output 4.5 per factory, efficiency step `0.001 × cap² / current`, carry-over, unused slots −1 a day down to 10; starting lines of the orders of battle and state owners from the start save |
| O9 | Occupation: when a state changes controller, what happens to its factories, how the map draws it | **done 2026-12-10** by `setcontroller`: more than half of the victory points; the owner loses the factories of a state another country controls; occupied provinces drawn in the controller's colour (`docs/CANON.md`, "Occupation") |
| O3 | Division stats shown by the game for known templates | **done** for Germany's "Infanterie-Division" (`docs/CANON.md`, "Division statistics") |
| O3b | How the division's piercing is averaged | **done**: over all battalions and companies; the designer truncates |
| M1 | Milestone M6: reference screenshots of the map (terrain and political, three zoom levels); does the map wrap around? | **done 2026-12-02**: 8 shots in `target/m6/original/`; the map wraps; terrain map mode keeps the political colours (see below) |
| M2 | Milestone M6: borders close up: demilitarised (pulse), Danish straits, impassable borders | **done 2026-12-03**: 19 shots in `target/m6/original2/` (see below) |
| M3 | Milestone M6: is the original's lighter red the bloom pass? Pulse timing | **done 2026-12-03**: 10 shots in `target/m6/original3/` (see below) |
| M4 | Milestone M6: do the black border lines and the strait dashes blend in linear light too? | **done 2026-12-04**: 62 shots in `target/m6/original4/`; the lines fit linear light, the dashes are nearly opaque (see below) |
| P1 | Milestone M4.5: does the original slow down as in-game time passes, and how many cores does it use? | **P1a done** (the game's own timers found; one month of 1936 in `docs/PROFILING.md`); **P1b run 2026-12-01**: 1936 to February 1944 (power cut), report in `docs/PROFILING.md`; 1944–1946 not measured |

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

### O2h: experience during a long battle

The defines give `UNIT_EXPERIENCE_PER_COMBAT_HOUR = 0.0001` and `UNIT_EXP_LEVELS = { 0.1, 0.3, 0.75, 0.9 }`: a
green division would become "trained" (no −25%) after about 1000 hours (≈ 42 days) of battle. Every battle where our
model is badly off lasts longer than that. Adding experience gain to the model fixes the medium battles but not
all (`docs/CANON.md`); this scenario shows what the game actually does.

1. Same setup as O2g (oracle playset, new 1936 game, played as ENG, `disable_weather`, paused).
2. Run `combat_analyzer ENG FRA CF_ORACLE_INF2_A CF_ORACLE_INF2_B 1 70` (a live battle of two-battalion divisions;
   in O2d it lasted about 64 days).
3. Click the battle icon. Hover over each side's attack value: screenshot the tooltip (it shows "experience −25%").
   Also hover over (or select) each division and screenshot its experience (the bar or percentage in the division
   panel), if shown.
4. Unpause at speed 3–5. Every ~10 in-game days, screenshot the same two tooltips and the date. The most important
   moments: when the experience line of a side changes or disappears (note the date and time), and whether both sides
   change at the same moment.
5. If the battle ends earlier, note the date and who won.

What we learn: whether experience grows in battle at all, how fast (≈ 42 days would match the define), whether both
sides grow alike or the weaker/smaller side grows faster, and whether losses take experience away.

Result of the first run (2026-11-29, screenshots of the attack tooltips): 1 Jan 12:00 and 11 Jan 1:00 both sides
"experience −25%"; 21 Jan 1:00 both still −25%; 31 Jan 24:00 no experience line on either side (the attacker's
attack exactly 12.0 × 1.05 tactic = 12.6, so "trained" is 0). Both sides became trained between 481 and 732 hours of
battle. At 11 Jan France had assigned a commander (de Lattre de Tassigny, "commander skill +13.75%") to the defender.

Second run (2026-11-29): the line disappeared from both sides at the same moment, between 18:00 and 20:00 on
28 January (654–656 hours of battle). Step 2 of O2h2 below is therefore done.

Result of O2h2 step 3 (2026-11-29): INF6 attacking INF2, the line disappeared from both sides at exactly 19:00 on
28 January (hour 655). The French AI assigned a commander almost at once (not tracked).

### O2h2: the exact moment, equal and unequal divisions

1. Same setup as O2h. Run `combat_analyzer ENG FRA CF_ORACLE_INF2_A CF_ORACLE_INF2_B 1 70`.
2. Speed 3–5 until **20 January**, then pause. From there on, step **one day at a time** (or speed 1–2) and hover
   over both attack values once a day, until the experience line has gone from both sides. Note for each side the
   first date (and hour, if you catch it) without the line. If the two sides lose it on different days, that matters.
3. New game, same setup. Run `combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF2_B 1 80` (six battalions attack
   two; O2e: about 70 days). Speed 3–5 until **10 January**, then check both sides once a day (or every two days)
   until both have lost the line, or until **20 February** — whichever comes first. Note the first date for each side.

What we learn: the exact gain per hour (from the hour of the change), and whether a small division fighting a large
one gains faster, slower or the same.

### O2i: experience on one side only

After O2h the model gains experience as the game showed (both sides "trained" at hour 655). It then fits the equal
battles but not the unequal ones (a strong attacker beats a weak defender about 17% too fast). The model fits seven of
the eight battles to within a few per cent only if experience does **not** raise the attacker's attacks, although the
tooltip in O2h showed the attacker's attack value rise (`docs/CANON.md`). In every battle so far both sides were
green and trained at the same hour, so the two cannot be told apart. `CF_ORACLE_INF6T_A/B` are INF6 with
`start_experience_factor = 0.2`.

1. Same setup as O2 (oracle playset, new 1936 game, paused, `disable_weather`).
2. First check what 0.2 means: run `combat_analyzer ENG FRA CF_ORACLE_INF6T_A CF_ORACLE_INF6_B 1 30`, click the
   battle icon and screenshot both attack tooltips. Expected: no experience line on the INF6T side ("trained"),
   "experience −25%" on the other. If the INF6T side shows something else (for example +25%), note it; the runs below
   are still useful.
3. New game, same setup. Run, one at a time:
   - `combat_analyzer ENG FRA CF_ORACLE_INF6T_A CF_ORACLE_INF6_B 1000` (trained attacker, green defender)
   - `combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF6T_B 1000` (green attacker, trained defender)
4. Screenshot the console after each.

Our predictions (1000 runs each, defender organisation lost is the deciding number):

| Battle | If experience raises the attacker's attacks | If it does not |
|---|---|---|
| INF6T attacks INF6 | ≈ 795 h, defender loses ≈ 34.8 organisation | ≈ 778 h, defender loses ≈ 24.7 |
| INF6 attacks INF6T | ≈ 443 h, defender loses ≈ 14.0 | ≈ 443 h, defender loses ≈ 14.0 |

The second battle checks the other half: if the trained defender loses clearly less than 14.0, the defender's
experience protects it in a way the model lacks (another way to get the same fit).

Result (2026-11-30): trained attacker 41 d 4 h, defender loses 41.18713 organisation (783 mp); trained defender
18 d 19 h, defender loses 14.16892 (269 mp). The attacker's experience does raise its attacks; the trained attacker
also takes much less damage than the model gives. Details in `docs/CANON.md`.

### O2j: experience gained in battle, and the trained attacker's resistance

After O2i two errors are left (`docs/CANON.md`, "Land combat resolution"). (1) The strong attacker against a weak
defender (6-2, 6-6H) and the equal battles fit only if the experience a division **gains during the battle** does
not raise the attacker's attacks, while its **starting** experience does (O2i). Another rule gives the same fit in
every battle so far: the defender's gained experience protects it. (2) A trained attacker takes about 15% less damage
from a green defender than any model gives. `CF_ORACLE_INF2R_B` (INF2) and `CF_ORACLE_INF6R_A` (INF6) start "regular"
(`start_experience_factor = 0.3`); a regular division does not reach the next level (0.75) in these battles.

1. Same setup as O2 (oracle playset, new 1936 game, paused, `disable_weather`).
2. Run `combat_analyzer ENG FRA CF_ORACLE_INF6T_A CF_ORACLE_INF6_B 1 60` (the O2i battle, live). Click the battle icon
   and screenshot, for **both** sides, the tooltips of the attack, the **breakthrough** (attacker) and the
   **defense** (defender). Expected for the trained attacker: breakthrough 18.0 with no experience line. If it shows
   more than 18.0, or a line that is not experience or a tactic, that is the missing factor. Then run at speed 3–5
   until **28 January**, step hour by hour around 19:00 and note, for each side, when its experience line changes
   (expected at 19:00: the attacker to "regular +25%", the defender loses "−25%").
3. New game, same setup. Run, one at a time:
   - `combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF2R_B 1000` (green INF6 attacks regular INF2)
   - `combat_analyzer ENG FRA CF_ORACLE_INF6R_A CF_ORACLE_INF6_B 1000` (regular INF6 attacks green INF6)
4. Screenshot the console after each.

Our predictions (1000 runs each, `crates/sim/tests/land_combat_o2j.rs`):

| Battle | Gained experience raises the attacker's attacks (or protects the defender) | It does not (best fit) |
|---|---|---|
| INF6 attacks INF2R | ≈ 1488 h, attacker loses ≈ 26.5 organisation | ≈ 1780 h, attacker loses ≈ 29.5–30.0 |
| INF6R attacks INF6 | ≈ 940 h, defender loses ≈ 50.4 | ≈ 940–1008 h, defender loses ≈ 50.4–53.7 |

The first battle decides (1): its defender starts regular and stays regular, so nothing protects it when the attacker
becomes trained at hour 655. The second shows (2) at a higher level: the model with no extra factor dies too soon
again if (2) is about experience; by how much tells whether the factor grows with the level.

Result (2026-12-01): the trained INF6T attacker's breakthrough tooltip shows 18.0, "changed by 100.00%" with no other
line; its attack 37.8 = 36 × 1.05 (Attack tactic); the green defender's attack 28.3 = 36 × 0.75 × 1.05 and defense
99.0 = 132 × 0.75. At exactly 19:00 on 28 January both lines changed: the attacker to "experience +25%", the defender's
"−25%" went away. INF6 attacks INF2R: attacker won 1000, 76 d 1 h = 1825 h, attacker org 36.69217 / mp 697 / eq
69.763, defender 59.07865 / 1124 / 112.447. INF6R attacks INF6: attacker won 827, defender 173, 46 d 10 h = 1114 h,
attacker 54.80895 / 1041 / 104.156, defender 58.69801 / 1115 / 111.599. Details in `docs/CANON.md`.

### O4: terrain and rivers

Milestone M4, step 4 starts with terrain. `common/terrain/00_terrain.txt` gives each category an attacker modifier
`units = { attack = ... }` (forest −0.15, hills −0.25, jungle −0.30; plains and desert none) and the defines give
`RIVER_CROSSING_PENALTY = -0.3` (small river) and `-0.6` (large). The wiki ("Land battle") says these cut the
attacker's attack **and breakthrough** and that all factors multiply. The two readings give clearly different battles
(below). The pairs were found with `oracle/tools/find_border_pairs.py <game dir> ENG FRA`, which scans `map/provinces.bmp`, `map/rivers.bmp`, `map/definition.csv` and
`history/states` for ENG–FRA borders; the plains pair of O2 came out of the same scan, as a check.

| Scenario | OOBs (ENG attacks from → FRA defends in) | Defender's terrain | Where (state files in `history/states`) |
|---|---|---|---|
| forest | `CF_ORACLE_O4_FOREST_A` 10764 → `_B` 12719 | forest, no river | Bahr al Ghazal → Equatorial Africa |
| hills | `CF_ORACLE_O4_HILLS_A` 4997 → `_B` 7963 | hills, no river | Borno → Cameroon |
| jungle | `CF_ORACLE_O4_JUNGLE_A` 12742 → `_B` 10803 | jungle, no river | British Africa → Ivory Coast |
| desert | `CF_ORACLE_O4_DESERT2_A` 10777 → `_B` 8124 | desert (control: no modifier), no river | British Somaliland → French Somaliland |
| river | `CF_ORACLE_O4_RIVER_A` 13213 → `_B` 7972 | forest, small river along the whole border | Gambia → French Africa (Senegal) |

Checked 2026-12-01 before the run: game revision `0fd124c5`; the installed mod is byte-identical to
`oracle/mods/clausefree_oracle` (all ten O4 files present); `cargo test --release -p sim --test land_combat_o4 --
--ignored --nocapture` reproduces the prediction table below.

1. Same setup as O2 (oracle playset, new 1936 game, paused, `disable_weather`). The ten files must be in the installed
   mod before the game starts.
2. Tooltips first: run `combat_analyzer ENG FRA CF_ORACLE_O4_RIVER_A CF_ORACLE_O4_RIVER_B 1 30` (as in O2g, the day
   limit puts a real battle on the map and prints nothing; this one is on the Gambia–Senegal border), open the battle and
   screenshot the attacker's **attack** and **breakthrough** tooltips and the defender's **attack** and **defense**
   (expected on the attacker: lines for terrain −15% and river crossing −30%, on breakthrough too if the wiki is
   right). Note the terrain shown in the battle window.
3. New game, same setup. Run one at a time, screenshot the console after each:
   - `combat_analyzer ENG FRA CF_ORACLE_O4_FOREST_A CF_ORACLE_O4_FOREST_B 1000`
   - `combat_analyzer ENG FRA CF_ORACLE_O4_HILLS_A CF_ORACLE_O4_HILLS_B 1000`
   - `combat_analyzer ENG FRA CF_ORACLE_O4_JUNGLE_A CF_ORACLE_O4_JUNGLE_B 1000`
   - `combat_analyzer ENG FRA CF_ORACLE_O4_DESERT2_A CF_ORACLE_O4_DESERT2_B 1000` (the first run used
     `CF_ORACLE_O4_DESERT_A/B`, an impassable pair, since removed)
   - `combat_analyzer ENG FRA CF_ORACLE_O4_RIVER_A CF_ORACLE_O4_RIVER_B 1000`

Our predictions (`crates/sim/tests/land_combat_o4.rs`, `Guesses::best_fit`, which gives 697 h / 21.9 on plains
against the original's 662 h / 20.8, so compare the **change from plains**, not the absolute numbers):

| Battle | Penalty on attack and breakthrough (wiki) | On attack only |
|---|---|---|
| plains (O2, measured 662 h, 20.79) | 697 h, defender loses 21.9 | 697 h, 21.9 |
| forest | 645 h (−7%), 17.2 | 691 h (−1%), 18.5 |
| hills | 610 h (−12%), 14.3 | 687 h (−1%), 16.2 |
| jungle | 593 h (−15%), 12.9 | 687 h (−1%), 15.1 |
| desert | 697 h, 21.9 (no change) | 697 h, 21.9 |
| forest + small river | 562 h (−19%), 10.5 | 685 h (−2%), 12.8 |

The defender wins all of them in both readings; the duration tells the readings apart (the attacker's breakthrough
decides how fast it is worn down), the defender's loss tells how big the penalty is.

**Result 2026-12-01** (revision `0fd124c5`; screenshots from the maintainer; details and reading in `docs/CANON.md`,
"Terrain and rivers in land combat").

Tooltips of the river battle (window picture: forest; no commander on either side), shown value = base × product of
the listed factors, cut to one decimal:

| Side, value | Shown | Base | Factor | Lines |
|---|---|---|---|---|
| attacker, soft attack | 16.8 | 36.0 | 46.85% | river crossing −30%, experience −25%, terrain −15%, offensive tactic +5% |
| attacker, breakthrough | 8.0 | 18.0 | 44.62% | river crossing −30%, experience −25%, terrain −15% |
| defender, soft attack | 28.3 | 36.0 | 78.75% | experience −25%, defensive tactic +5% |
| defender, defense | 99.0 | 132.0 | 75.00% | experience −25% |

`combat_analyzer ... 1000` (the attacker lost all 1000 in every battle and always ended at 59.09–59.10 organisation
lost, 1123–1124 manpower, 112.3–112.6 equipment):

| Battle | Duration | Defender org lost | Defender manpower | Defender equipment |
|---|---|---|---|---|
| plains (O2, 1000 runs, revision `8873ec77`) | 662 h | 20.79 | 394 | — |
| plains (O4b, `CF_ORACLE_INF6_A/B` again, `0fd124c5`) | 27 d 14 h = 662 h | 20.78048 | 394 | 39.508 |
| desert (O4b, `CF_ORACLE_O4_DESERT2_A/B`) | 27 d 14 h = 662 h | 20.81338 | 395 | 39.559 |
| forest | 27 d 12 h = 660 h | 17.60446 | 334 | 33.466 |
| hills | 27 d 14 h = 662 h | 15.56557 | 295 | 29.553 |
| jungle | 28 d 7 h = 679 h | 14.87945 | 283 | 28.303 |
| desert | failed: "Failed to start combat, are the oob units not next to eachother?" | | | |
| forest + small river | 25 d 16 h = 616 h | 11.44683 | 217 | 21.763 |

The battles were matched to the commands by the order they were run; the map behind the console agrees for jungle
(Accra), river (Banjul) and desert. The desert pair failed because both states, North Darfur and B.E.T., have
`impassable = yes` in `history/states` (`error.log` shows nothing about it). `find_border_pairs.py` now skips
impassable states and `impassable` borders of `map/adjacencies.csv`; the new desert pair is `CF_ORACLE_O4_DESERT2_A/B`.

**O4b: the desert control and a plains control on the current revision. Done 2026-12-01.** Same setup as step 3,
then, one at a time, screenshot after each:

- `combat_analyzer ENG FRA CF_ORACLE_O4_DESERT2_A CF_ORACLE_O4_DESERT2_B 1000`
- `combat_analyzer ENG FRA CF_ORACLE_INF6_A CF_ORACLE_INF6_B 1000` (O2 again: plains on `0fd124c5`)

Both rows are in the table above (attacker: 59.09471 / 1122 / 112.301 in the desert, 59.09564 / 1123 / 112.39 on
plains; the map behind the console shows Djibouti and Niamey). Plains on `0fd124c5` repeats O2 (662 h, 20.78 against
20.79), so the comparison of O4 with O2 holds across the game update; the desert, which has no attacker modifier, is
the same battle as plains. With the plains equipment loss known, the defender's equipment lost also follows the attack
factor: 33.466 / 39.508 = 0.847 (forest), 0.748 (hills), 0.716 (jungle), 0.551 (forest + river), per battle.

### O6: tank designs and a tank division (milestone M8)

Before this run ClauseFree computed a design's stats as `type value × (1 + Σ shares) + Σ additions`
(`docs/CANON.md`, "Equipment designs"), a guess from the wiki's chassis table. This scenario reads the game's
own numbers.

1. Oracle playset (no other mods), **all DLC enabled** (No Step Back is needed for designs), new 1936 game as
   Germany (GER), stay paused.
2. Production, then the light tank design list: open "Panzer I Ausf. A" in the tank designer (view only, change
   nothing). Screenshot the stats panel: speed, reliability, soft and hard attack, piercing, breakthrough, defense,
   armour, hardness, fuel use, production cost. Hover the speed and the reliability to show their breakdown
   tooltips and screenshot those too (they show how the parts combine).
3. Do the same for "Panzer II Ausf. A" (light tank chassis 2: a chassis with `module_add_stats_multiplier`).
4. Division designer for "Panzer-Division": screenshot the statistics panel, as in O3.

Our prediction before the run (installed game `0fd124c5`, `cargo run --release -p sim --example designs -- GER Panzer`):

| | Panzer I Ausf. A | Panzer II Ausf. A |
|---|---|---|
| speed | 7.65 km/h | 8.6 km/h |
| reliability | 86.45% | 91.75% |
| soft / hard attack | 8 / 2 | 15.75 / 5.25 |
| piercing | 6 | 20 |
| breakthrough | 10.25 | 14.5 |
| defense | 2 | 2 |
| armour | 17.5 | 25 |
| hardness | 80% | 80% |
| fuel use | 2.25 | 2.15 |
| production cost | 6.58 | 8.11 |

"Panzer-Division" (4 light armour with Panzer I Ausf. A, 2 motorised, support recon, engineer, artillery), before
any technology bonus: soft 61.9, hard 12.1, defense 101.72, breakthrough 76.65, piercing 5.4, armour 11.67,
hardness 56.7%, speed 4 km/h, HP 67.2, organisation 22.2, width 12. The designer shows one decimal and truncates
(O3b).

What we learn: whether shares apply to the type's value only or to the sum, whether the chassis'
`module_add_stats_multiplier` scales module additions, how upgrade levels enter, and how far 1936 technologies move
a tank division.

**Done 2026-12-09** (installed game `0fd124c5`, all DLC; the version number was not noted). Run by the maintainer;
seven screenshots: Panzer I stats with the speed and reliability tooltips, "Panzer II" stats (engine 3, armour 3;
the designer shows its name as "Panzer II Ausf. A") with the speed and soft attack tooltips, the Panzer-Division
designer with and without the soft attack tooltip (which gave no breakdown). Production list: Panzer I Ausf. A
5.6, Panzer II Ausf. A 6.4 and 6.6.

| | Panzer I Ausf. A | Panzer II (armour 3) |
|---|---|---|
| speed | 7.9 km/h | 8.6 km/h |
| reliability | 86.4% | 91.0% |
| HP (battalion) | 3.2 | 3.3 |
| soft / hard attack | 8.0 / 2.0 | 15.7 / 5.2 |
| piercing | 6.0 | 20.0 |
| breakthrough (battalion) | not visible | 20.8 |
| defense | not visible | 2.3 |
| armour | not visible | 26.1 |
| hardness | not visible | 80.0% |
| fuel use | 2.25 | 2.15 |
| production cost | 5.64 | 6.63 |

Tooltips: Panzer I speed = chassis +5.0, gasoline engine +1.3, Christie +1.1, armour −0.1, engine +0.5; reliability =
chassis +95.0%, engine −7.1%, armour −1.4%. Panzer II speed = chassis +6.0, gasoline engine +1.4, Christie +1.2,
armour −0.3, engine +0.3, autocannon −0.1; soft attack = autocannon +15.7. Panzer-Division (shown with Panzer II):
speed 8.6, HP 72.6, organisation 22.2, recovery 0.27, recon 1.5, suppression 14.4, weight 5.8, supply 1.21, average
reliability 86.9%, soft 92.9, hard 25.1, air 0, defense 102.9, breakthrough 112.8, armour 17.4, piercing 14.7,
entrenchment 2.0, width 12, hardness 56.6%; manpower 5500, training 180 days, fuel capacity 585.6, fuel use 12.20;
artillery 12, infantry equipment 250, trucks 90, support equipment 40, light tanks 240.

Result: **the prediction was wrong** on speed, breakthrough, defense, armour and cost. Shares multiply the type
value *plus* every addition (Christie's +20% gives 1.1 = 0.2 × 5.9); the design team's organization adds its
`initial_trait` bonus as one more share (Daimler-Benz: −5% armour, defence, cost); the screens cut digits. The
designer's breakthrough and HP are the battalion's (sub-unit +15% breakthrough; HP from `scaled_by_reliability`).
Division speed comes from `transport` equipment. With these rules every number above is matched
(`crates/sim/tests/design.rs`, `oracle_o6_tank_designs`); see `docs/CANON.md`, "Equipment designs" and "Division
stats". Not used: recovery, recon, suppression, weight, supply, average reliability, entrenchment, costs (not
computed by ClauseFree yet).

### O7: organisation regained at rest and while marching (milestone M8)

Question: how fast a division regains organisation out of battle, and what `HOURLY_ORG_MOVEMENT_IMPACT = -0.2`
("how much org is lost every hour while moving") does. The wiki says only that divisions not in combat regain "at a
fixed rate" plus their recovery rate.

Setup (run by Claude through computer use on 2026-12-09, installed game 1.20.1 `0fd124c5`, oracle playset, all
DLC, not Ironman, difficulty normal):

1. Install `history/units/CF_ORACLE_O7.txt` (three divisions "CF Oracle O7 INF6": six infantry battalions, no
   support, as in O2) before starting the game.
2. New 1936 game as Poland (POL), paused. Console: `eval_effect load_oob = CF_ORACLE_O7` creates A (province 402,
   state Poland, infrastructure 4), B (6546, Polesie, 2) and C (467, Poland, 4). Division details: organisation 60,
   recovery rate 0.30, average reliability 90%, speed 4 km/h.
3. Select a division and type `damage_units 60 0`: its organisation becomes 0. Run at speed 1 and pause about every
   hour; read the organisation from the tooltip of the division's row in the selection panel ("Organisation: x/60",
   cut to a whole number) and the time from the top bar.
4. The tooltip of the **organisation bar** at the left of that row shows "Hourly Recovery" with its terms. Read it for
   divisions at rest and marching, in states of different infrastructure.
5. `teleport` switches on a teleport tool (a right click then moves the selected division at once); type `teleport`
   again to switch it off. A move order into the division's own province cancels its order.

Pitfalls: starting `hoi4.exe` and then bringing "Hoi4" to the front through computer use started a second game; the
helper `tools/m1_window.ps1` acts on the first `hoi4` process, so close the extra one. In that session clicks on the
right third of the screen did nothing; scroll the camera with the mouse at the screen edge instead.

**Done 2026-12-09.** Tooltips ("Hourly Recovery"):

| division, place | organisation | terms | hourly |
|---|---|---|---|
| A, Warsaw (infra 4), resting | 45/60 | 0.30 × (1 + infrastructure 15% − reliability 3%) | +0.336 |
| C, Kielce (infra 3), resting | 9/60 | 0.30 × (1 + 5% − 3% + low organisation 100%) | +0.606 |
| B, Polesie (infra 2), resting | 60/60 | 0.30 × (1 − 5% − 3% − high organisation 50%) | +0.126 |
| B, Polesie, marching | 60/60 | 0.30 × (1 − 5% − reliability 10% − moving 20% − 50%) | +0.045 |

Hourly readings (hours after `damage_units`): A from 1 January 12:00 in Warsaw: 1 h 0, 5 h 3, 9 h 5, 17 h 10,
32 h 17, 54 h 25, 56–58 h 26, 59–61 h 27, 62–64 h 28, 65–67 h 29, 68–69 h 30, 96–97 h 39, 98–100 h 40, 101–103 h
41, 104–105 h 42, 110 h 44, 115 h 45. C zeroed in Warsaw on 4 January 9:00: 1 h 0, 2–3 h 1, 4 h 2, 5–6 h 3, 7 h 4,
13 h 8, 19–20 h 12, 21–22 h 13, 23 h 14, 24–26 h 15, 27 h 16. C zeroed while marching through Kielce: 9 h 4, 22 h
11. C marching at 60/60 for 32 hours stayed 60/60. C zeroed resting in Kielce: 1 h 0, 2–3 h 1, 4 h 2, 5–6 h 3,
11 h 6, 16 h 9.

Result: every reading follows `recovery × (1 + terms)` with the terms of the tooltips (0.636 and 0.336 an hour in
Warsaw, 0.525 marching in Kielce, 0.606 resting in Kielce); moving lowers the regain and never removed organisation
here. See `docs/CANON.md`, "Organisation regain"; tests `crates/sim/src/organisation.rs`,
`crates/sim/tests/organisation.rs`.

### Plain-text saves: reading the game's state from its own files (O5, O8)

The game writes its whole state to a save. With `save_as_binary=no` in
`Documents/Paradox Interactive/Hearts of Iron IV/settings.txt` the save is text (`HOI4txt`), and the console command
`savegame` writes one at any moment (`documentation/console_commands_documentation.md`). Reading it is black-box
observation: nothing but the file the game wrote. Saves are about 60 MB; they hold the player's user name, so they
stay on this machine. Readers (awk, one line per item):

- `tools/save_research.awk`: every technology in a research slot with its `research_points`;
- `tools/save_production.awk`: every military production line (`produced`, `active_factories`, `speed`, `cost`,
  efficiencies);
- `tools/save_divisions.awk`: every division's `location`, `previous`, `movement_progress` and organisation.

`tools/m1_window.ps1` drives the game: `console "gamespeed 3"`, `console "gamespeed 0" "savegame"`, `sshot` (a
scaled screenshot) and `crop` (part of the window at full size). No computer use was needed. Speed 1 runs about 2
seconds an in-game hour, speed 3 about 5 hours a second.

Run of 2026-12-10 (installed game 1.20.1 `0fd124c5`, all DLC, oracle mod enabled (it only adds OOB files), not
Ironman, difficulty normal): new 1936 game as Germany, `savegame` at the start; `observe` (the AI plays every
country); daily saves 4 to 10 January; `tag POL` and the research screen; then saves every 1 or 2 hours from
13 January 20:00 to 15 January 01:00. Afterwards `save_as_binary` was set back to `yes` and the 29 saves of the run
were moved to the Recycle Bin. Pitfall: GNU `sed -i` in Git Bash dropped every `\r` of `settings.txt` (CRLF); edit
that file with PowerShell and check its size.

### O5: land movement (milestone M8)

Question: how long a division takes to cross a province, and what the path cost and speed rules are (`docs/CANON.md`,
"Land movement" had only the wiki's description).

Method: in the hourly saves, a division's `movement_progress` grows by the same amount each hour while it stays in
`location`; when `location` changes from A to B between two saves one hour apart, the edge A→B is
`progress before + hourly gain − progress after` long (what is left carries over). 25 such crossings; 15 were by sea
(naval transport, 0.54 to 0.60 an hour), 10 on land. `cargo run --release -p sim --example edge_hours` prints our
cost of an edge (lines `<from> <to>` on standard input).

| edge | terrain | game length | game gain an hour | pixel line (dx, dy) |
|---|---|---|---|---|
| 9804 → 11785 (USA) | forest → hills | 6.5 | 1.0 | (12, 0) |
| 370 → 9293 (SOV) | forest → forest | 6.5 | 1.0 | (12, −1) |
| 6035 → 6095 (SOV, cavalry) | forest → forest | 6.5 | 1.25 | (1, 12) |
| 9985 → 10055 (JAP) | hills → hills | 5.0 | 1.0 | (−9, −3) |
| 12006 → 1183 (JAP) | hills → hills | 3.5 | 1.0 | (−6, −5) |
| 10125 → 12097 (JAP) | urban → plains | 4.63333 | 1.0 | (11, −5) |
| 7110 → 4164 (JAP) | urban → hills | 3.2 | 1.0 | (5, −5) |
| 4780 → 7800 (SOV) | forest → plains | 8.66666 | 1.0 | (19, −1) |
| 10639 → 12691 (SOV) | plains → forest | 14.16666 | 1.0 | (32, 3) |
| 12540 → 10661 (SOV) | plains → forest | 11.16666 | 0.75 | (−26, 9) |

The pixel lines are between our province centres, whose offsets equalled those of the game's unit positions
(`map/unitstacks.txt`) for all 20 provinces (the absolute row differs by 1 or 2 pixels). The Soviet infantry is
"Strelkovaya Diviziya" (9 infantry, support artillery: 4 km/h).

Result: progress per hour = speed / 4; an edge is the sum over the `max(|dx|, |dy|) + 1` pixels of the line of
`movement_cost / 3` (forest and hills 1.5, plains 1.0, urban 1.2): the first five rows exactly; the mixed ones fit
with a whole number of pixels of each terrain (12 of 20, 19 of 33 and 13 of 27 forest pixels), and our tracer is 1
to 3 pixels off on three of them with every variant tried; reading each pixel's terrain from `terrain.bmp` makes 7
of 10 exact (5 with the province's terrain). Infrastructure 1 to 3 levels below the maximum did not slow anyone.
The division at 0.75 has the same template as one at 1.0: cause not found. See `docs/CANON.md`, "Land movement";
tests `crates/sim/src/movement.rs` (`oracle_o5_edge_lengths`),
`crates/sim/tests/slice.rs`, `crates/sim/tests/slice_real.rs`.

### O8: research and production (milestone M8)

Question: how research points and the ahead-of-time penalty work, and how military factories produce
(`docs/CANON.md`, "Research" and "Production" were wiki-only).

Research: in the saves a researched technology of cost 1.5 has `research_points=165`; the slots gain +1 a day
(Poland), +1.01 (Germany), +1.05 (Albania), +1.08 (England). Poland's research screen on 10 January 1936 15:00
showed 100, 155 and 210 days left in its slots (10 points done of 110, 165, 220) and, for technologies ahead of time,
537 (`infantry_weapons2`, cost 1.5, 1938), 888 (`improved_infantry_weapons`, 2, 1939), 1143
(`improved_infantry_weapons_2`, 2, 1940) and 971 (`support_weapons3`, 1.5, 1940); 535 for the first on 13 January
20:00. The continuous form of the wiki's penalty, `D = 365/2 × (1 + 2T) × (1 − e^(−2N/365))` with `T` the years
until 1 January of the start year and `N` the points, gives 537.3, 888.1, 1143.7, 971.7 and 535.4. (The tree's boxes
show the name of the equipment a technology enables: "wz.38 «Морс»" is `improved_infantry_weapons`. Clicking
"Research" opened the design-organisation dialog; the swap of a slot was not finished.)

Production: daily saves 4 to 10 January. Poland's line 43 (1 factory at 50%, cost 4): `produced` 1.82532, `speed`
2.25634, next day 0.08166. England's line 11 (cap 50): 48.10412, 48.15609, 48.20800, 48.25985, 48.31164, 48.36340,
48.41510 (step × efficiency 2.5 ± 0.0006). Lines at a cap of 53 grow with step × efficiency 2.8096. Unused slots: 50,
49, 48, ... and Afghanistan's stop at 10. Output per factory at 100% efficiency (`speed / factories / efficiency`):
Guangxi 4.5000 (stability 50%, no modifiers), Poland 4.51268, most others 1.15 to 5.66. `energy_production_cost`:
need 0 for all 439 countries. The orders of battle start lines (`history/units/POL_1936.txt`, `instant_effect`,
`add_equipment_production` with `efficiency = 100`), which the first save shows at the country's cap (50 or 53).

Start save (read again on 2026-12-10 from the run's first save, 1 January 1936 12:00, before it was deleted): the
starting lines of the orders of battle. Germany's eight lines are `GER_1936_nsb`'s five, then `GER_1936_air_bba`'s
three, in file order; each shows `progress` × cost plus one day of output (line 1, rifles: 0.1 × 0.5 + 5.283 × 5 =
26.465, 52 rifles and `produced=0.465`; line 2: 0.3 × 4 + 5.283 = 6.483, `produced=2.483`), used slots one growth
step above `efficiency` (50 → 50.05618 at cap 53) and the rest one point below (49). Poland's `efficiency = 100`
lines start at the cap (53 and 50). Three days later Germany's third line, raised from 1 to 4 factories, had slots
50, 48.10412, 48.10412: the added slots kept their decayed efficiency. Line counts per country equal ours for all
countries once the designs we skip are counted (169 lines: 145 opened, 24 designs; `cargo run -p sim --example
start_lines`). The same save gave the owners of all 1081 states (equal to ours once undated `IF` chains and the
`1936.1.1` blocks of the state histories run) and the divisions per country (1218; ours 1204, see
`docs/M8_SLICE.md`).

Result: see `docs/CANON.md`, "Research" and "Production"; tests `crates/sim/src/research.rs`
(`oracle_o8_research_days_ahead_of_time`), `crates/sim/src/production.rs` (`oracle_o8_efficiency_steps`,
`oracle_o8_output_carries_over`).

### M1: reference screenshots of the map (milestone M6)

Purpose: pictures of the original to put next to ClauseFree's (`tools/map_screenshots.ps1` takes ours into
`target/m6/`), and two questions: does the map wrap around east-west, and how exactly can the camera be placed.
No mod needed. This is a first, trial run: how well the camera can be repeated is part of the result.

1. Game settings: windowed mode, resolution **1600 × 900**; graphics settings as you normally play (write them down,
   especially texture quality).
2. New game, 1936, any country; stay paused. Console: `nopausetext` (hides the pause banner).
3. For each of the two map modes, **political** (the default) and **terrain** (the map mode buttons), take three
   screenshots with any tool (Steam F12, or Win+Shift+S and paste into Paint); PNG if possible:
   - `world`: zoomed out as far as the game allows;
   - `europe_x2` and `europe_x8`: console `goto_province 6377` (centres on it), then zoom in to a middle and to the
     closest level. Write down how many mouse-wheel steps from fully zoomed out each one took.
4. Wrap-around: zoomed out, scroll the map west past Alaska. Does Siberia appear on the left (the map repeats), or
   does it stop? Same eastwards past Kamchatka.
5. Send back the six pictures, the wheel-step counts, the settings and the answer to step 4.

Helper for running it by script: `oracle/tools/m1_window.ps1` (screenshot of the game window's client area, clicks,
exact mouse-wheel steps, console commands). `wshot` takes the picture from the window itself (`PrintWindow`), so
windows lying on top of the game (an assistant's overlay, notifications) do not get into it; `shot` copies the screen.

**Done 2026-12-02** (game 1.20.1.0.0fd1, started as `hoi4.exe` without the launcher; the main menu shows "Couldn't
verify ownership of item(s)", which did not stop anything). Run by an assistant through `m1_window.ps1`, the
maintainer watching.

- Settings (`settings.txt`): windowed 1600 × 900, `multi_sampling=4`, `maxanisotropy=4`, `shadows=no`,
  `texture_quality=0`, `draw_hires_terrain=no`, `draw_postfx=no`, `high_gfx_shaders=yes`, `draw_map_full_res=yes`,
  `camera_tilt=100`, `centered_zoom_in=yes`; everything else in `mapRenderingOptions` on. Language Russian. No mods.
- State: 1936 scenario, Germany, 12:00 1 January 1936, never unpaused. Console: `nopausetext`, `debug_nogui`
  (hides all interface, unit counters and tooltips; also hides the console itself, see pitfalls).
- Camera recipe, repeatable: wheel 60 steps out at the window centre (fully out), N steps in at the centre, then
  `goto_province 6377` (Hanover), wait until the camera stops, Escape (clears the province selection that `goto`
  leaves), screenshot. For N > 14 the camera is centred at N = 14 first and again at N: `goto` glides there, slowly
  when close.
- Shots in `target/m6/original/` (not committed): `political_*` and `terrain_*` for `world` (N = 0), `europe_x2`
  (N = 21, about the extent of our `--scale 0.5`), `europe_x8` (N = 28, about our `--scale 0.125`) and `europe_max`
  (N = 32, the closest zoom; more steps change nothing). `wrap_dateline_terrain.png`: the camera on province 1135
  (the westernmost land province of `provinces.bmp`) at N = 18. Side-by-side pairs with ours: `target/m6/compare/`.
- Wrap-around: **yes**. Centred on province 1135, the screen shows Kamchatka on the left and Alaska with the Aleutians
  on the right, with no gap: the left and right edges of the map join. A straight north-south line is seen in the
  sea where the edges meet (not examined further).
- What the original shows (by eye):
  - Fully out, the whole map width fills the window; above and below it a metal frame with the game's logo on top
    covers the polar rows. The night side of the globe is darkened, with a curved day-night line (noon in Europe).
  - The camera is tilted (perspective), not straight down: the top of the screen shows more map than the bottom. How the
    tilt changes with zoom was not measured.
  - The **terrain map mode** (button "Режим карты: местность", key F5) keeps the political colours: at N = 0 and 21
    it looks almost like the political mode; from N = 28 the terrain fill shows through more strongly, state names
    appear and railways are tinted. The political colour fades out close up in both modes: at N = 32 the ground,
    forests and 3D models of cities, factories, airfields, bridges, trains and soldiers are seen.
  - Country names lie on the map, curved, at all zooms down to N = 21; at N ≥ 28 the political mode shows no names.
  - One wheel step changes the zoom only a little: 32 steps from fully out to closest.

Pitfalls found on the way (kept here so the next run does not repeat them):

- With `corner_scrolling=yes` (the default) a mouse pointer **outside** the window counts as touching its edge: the
  camera scrolls without end and `goto_province` seems to do nothing. For the run it was set to `no` in
  `settings.txt` (game closed) and restored afterwards. With it off, the pointer is parked 60 px below the window.
- The pointer over the map highlights the province under it; with the pointer outside the window there is no
  highlight in the `debug_nogui` shots.
- Moving the mouse cancels the glide of `goto_province`; send `goto` after the pointer is parked.
- `debug_nogui` also hides the console, so `console` in `m1_window.ps1` types blind. If one toggle key is lost the
  console's open/closed state is inverted and typed letters go to the game as hotkeys (W opens research, and so
  on). Turning the interface on for anything but the shots avoids this.
- With the game window not in front, the hover state freezes (a tooltip stays), so it is not a way to hide the
  pointer.

Our matching views: `terrain_world`, `terrain_europe_x2`, `terrain_europe_x8` and the same for `political_*`
(window 1600 × 900; `--scale 0.5` and `--scale 0.125` are 2 and 8 screen pixels per map pixel).

### M2: borders close up (milestone M6)

Purpose: check the border lines of `render::borders` where M1 shows none or too little: impassable borders, the
demilitarised highlight (and its pulse), the strait crossings.

**Done 2026-12-03** (same game, settings and start as M1; Germany, 1 January 1936, paused). Run by an assistant with
`m1_window.ps1` plus the desktop app's computer-use tools, the maintainer at the computer.

- Camera recipe, changed from M1: wheel 60 steps out at the window centre, 14 in, pointer parked below the window,
  `goto_province <id>`, wait 8 s; then a **right click on open sea** clears the province selection (instead of
  Escape, see pitfalls); then the remaining wheel steps at the window centre, no second `goto`. Shots with
  `debug_nogui` on, taken by `wshot`. Repeating M1's `europe_x8` this way (`political_europe_x8_check.png`) gives
  the same picture as M1's.
- Shots (`target/m6/original2/`, wheel steps from fully out): Rhineland, province 563, at 28 (seven shots 0.4 s
  apart: `political_rhine_x8*.png`, framed as M1's `europe_x8`; and `rhine_n28`) and 32 (`rhine_max`, four
  shots); Danish straits, Fyn 3325, at 28 and 32; Himalaya, 1996, at 21 and 28; Sahara, 1043, at 21 and 28.
  Matching ClauseFree shots and pairs: `target/m6/borders3/`. Results in `docs/CANON.md`, "Border lines".
- Ours at `--scale 0.125` shows these places closer than the original at 28 steps (Denmark, North Africa): the
  match between wheel steps and our scale was set on Europe at M1 and does not hold everywhere (the tilted camera).

Pitfalls found on the way:

- **Escape stops the assistant.** In the Claude desktop app, while computer use is active, an Escape key press
  (even one sent by a script to the game) stops the assistant's turn. Two runs were cut off that way; the game
  was found closed after the second. Do not send Escape; clear the selection with a right click on sea.
- A right click on land opens the diplomacy window of that country and outlines it in green: right-click sea only.
- `m1_window.ps1` types console commands by character and opens the console by scan code, so the keyboard layout
  (Russian at the time) does not matter.
- `corner_scrolling` was set to `no` for the run and restored from a copy afterwards, as in M1.

### M3: demilitarised red without bloom (milestone M6)

Purpose: the original's demilitarised red is far lighter than the shader's formula gives when blended as stored
values; its bloom pass (on in the M1/M2 settings) was the first suspect. Also: the unit of the shader's time.

**Done 2026-12-03** (same game, settings and start as M2, except `draw_bloom=no`; `settings.txt` copied before and
restored after, the game closed with the process). Run by an assistant with `m1_window.ps1` alone (new `rclick`
action for the right click on sea), the maintainer away.

- Camera as M2's `rhine_n28`: `nopausetext`, `debug_nogui`, wheel 60 out, 14 in at the centre, pointer parked
  below the window, `goto_province 563`, 8 s, right click on open sea (300, 400), 14 more steps at the centre.
- Ten `wshot` calls back to back (`nobloom_rhine_x8_t0..9.png`, the start time of each call logged): 0.667 s
  apart.
- Results (`docs/CANON.md`, "Border lines"): the red is as light as with bloom, so bloom is not the cause; the
  number of red pixels per shot fits `sin(2.5 × t)` with t in seconds (best rate 2.50 rad/s, 1 % of the
  variance left); the middle of one state line, frame by frame, fits the shader's formula blended in linear light.
- Pitfall: the shots' times are those of the calls, not of the captures; only the spacing was used.

### M4: plain border lines and strait dashes close up (milestone M6)

Purpose: M3 found the demilitarised red blended in linear light. Do the plain (black) border lines and the strait
dashes blend that way too? At 28 steps they were too thin to measure, so this run looks at them at the closest zoom,
without rain or snow, over grounds of very different brightness.

**Done 2026-12-04** (game 1.20.1.0.0fd1; Germany, 12:00 1 January 1936, paused). Run by an assistant with
`m1_window.ps1` alone, the maintainer away.

- Settings: `settings.txt` copied before and restored after (compared equal), with `corner_scrolling=no`,
  `draw_bloom=no` and `draw_weather_effects=no` for the run. The window was **1920 × 1080 borderless**, not M1's
  1600 × 900: the game now takes its window mode from `pdx_settings.txt` (`display_mode="borderless_fullscreen"`)
  and rewrites the size in `settings.txt` at start, so editing that file has no effect. Window coordinates below are
  for 1920 × 1080; the pointer was parked in the bottom-right corner (1919, 1079), as there is no room below the
  window.
- Start from the main menu by clicks: (960, 290) single player, (960, 420) "Начать игру", (828, 440) the 1936
  scenario, (1108, 758) confirm, (1044, 876) select country (Germany was preselected), (1778, 1038) start. Each
  screen was checked with `wshot` before the next click.
- Console `nopausetext`, `debug_nogui`. Camera per view: wheel 60 out and 14 in at the centre (960, 540), pointer to
  the corner, `goto_province <id>`, 8 s, a shot to pick a point of open sea, a right click there, 18 more steps at
  the centre (32 in all), 4 s, then ten `wshot` calls back to back (two for Fyn), averaged per pixel because the
  water moves (single frames differ by up to 130 levels on water).
- Views (`target/m6/original4/`, not committed; `<view>_n32*.png`): `gerhol` (province 9281, the
  German-Dutch border), `gerpol` (11343, Pomerania and the Baltic), `fyn` (3325, also at 30 steps), `messina` (4159,
  also at 28), `bosph` (9833), `tsugaru` (9859; Japan lies on the night side at 12:00 in Europe).
- Analysis: `python oracle/tools/line_blend_fit.py target/m6/original4` (numpy only; about 20 s). Results in
  `docs/CANON.md`, "Border lines" and "Strait crossings".

Pitfalls found on the way:

- `draw_weather_effects=no` removes the rain and snow particles, not the white haze: soft white patches remain over
  land and sea and lie **over** the lines (a red line fades inside one at the Bosphorus, province lines fade under
  them in the Netherlands). Measure away from them.
- Use a shot at 14 steps to pick the sea point for the right click: the view is centred on the province, so a fixed
  point is not always sea.

### P1: where the original spends its time (milestone M4.5)

Questions. (a) Does the time to simulate one in-game month grow as the date advances, and by how much? (b) How many
cores does the game keep busy, and how much of the work sits on one thread? (c) Which systems take the time?
Everything here is black-box: operating-system counters for the process, file timestamps, and what the game's own
documented console commands print and write. No debugger, no injection, no disassembly. The game's timing files name
the blocks they measure; we use those names only as labels for where time goes, never as a description of how
anything is computed.

The instruments:

- The console (`documentation/console_commands_documentation.md`; none of these is marked "not available in release
  build"). What they do was found out in P1a:
  - `gamestate_timer on` / `off`: on `off` the game writes `logs/gametimer_<date>_<time>.tsv`, one row per in-game
    hour, day and week with the wall seconds it took, and prints the averages.
  - `timer_restart`, then later `timer_dump`: writes `logs/timer_dump_<id>.txt`, one row per in-game hour with the
    milliseconds of the whole tick (`FULL_TICK`) and of each system (`SUPPLY`, `COUNTRIES_PARALLEL`, `AI_ACTORS`,
    `UNITS`, `COMBAT`, ...). `timer` prints the averages to the console.
  - `profile` (**no argument**) starts the game's profiler; a second `profile` stops it and writes
    `logs/profiler.log` (JSON, nested blocks with wall time, calls and thread counts), overwriting the previous one.
    The documented `profile on` and `profile print` answer "invalid args" on `0fd124c5`. The installation ships a
    viewer, `tools/profiler_json_visualizer.html`.
- `tools/timer_summary.py [--by month|year] <timer_dump files>`: milliseconds per in-game hour and each system's share.
- `tools/profile_tree.py <profiler.log>`: wall time, threads and largest children of each profiled section.
- `tools/profile_sampler.ps1` reads, every 5 s, the CPU time of `hoi4.exe` and of each of its threads, its memory,
  and the timestamp of `save games/autosave*` (with monthly autosave each rewrite marks an in-game month). It also
  copies every new `profiler.log`, `timer_dump_*.txt` and `gametimer_*.tsv` into its output folder, so overwritten
  profiles are kept. Checked 2026-12-01 on a stand-in process (one busy thread shows as 1.0 core and share 1.0;
  rewritten files are caught and copied once each), **not yet on the game**.
- `tools/profile_summary.py <folder>` prints the sampler's data per autosave segment.

Setup: the playset with **no mods at all** (not even the oracle mod), single player, not Ironman. Write down the game
version, the resolution and graphics preset, and close other heavy programs. Do not move the camera or the window
during a run: drawing costs time too, and it should stay the same from start to end. For a run of many hours set
Windows' power plan so the computer **never sleeps** (the screen may turn off); a sleep pauses the game and the
sampler and leaves a hole in the data. The sampler's folder (`profile_*/`) is ignored by git.

Checked 2026-12-01 before P1b: `settings.txt` has `autosave="MONTHLY"`; the sampler's default folders resolve to
`Documents/Paradox Interactive/Hearts of Iron IV/save games` and `.../logs` on this machine.

**P1a: what the game's own timers print. Done 2026-12-01** (revision `0fd124c5`, Ryzen 5 3600, 6 cores / 12
threads; Germany played, speed 5, 1 January 12:00 to 31 January 04:00 1936, 712 in-game hours). Console order was:
`gamestate_timer on`, `timer_restart`, `profile on` (invalid args), `help profile`, `profile`, `gamespeed 5`, one
month, `gamespeed 0`, `timer`, `timer_dump`, `profile print` (invalid args), `profile`, `gamestate_timer off`.
Results are in `docs/PROFILING.md`.

**P1b: a long run, 1936 to 1946, with nobody at the computer.**

The yearly console steps are typed by `tools/p1b_autopilot.ps1`. It presses keys in the game window as a person would
and reads the files the game writes; nothing is injected. It counts in-game months from rewrites of the monthly
autosave and checks the count against the date on the last row of every `timer_dump` it asks for (and corrects it).
Plan: on 1 February 1936 `profile` (off); every 1 January `gamespeed 0`, `timer_dump`, `timer_restart`, `profile`
(on), `gamespeed 5`; every 1 February `profile` (off); on 1 January 1946 `gamespeed 0`, `timer_dump`,
`gamestate_timer off`. Safety: keys go
only to the game's window when it is in front; each step must produce its file (`timer_dump_*.txt`, `profiler.log`,
`gametimer_*.tsv`), or the autopilot stops pressing keys for the rest of the run and only logs. While it runs, Windows
is asked not to sleep or turn the display off. Log: `<folder>/autopilot.log`.

Checked 2026-12-01 **without the game**, against a stand-in window that plays the console (opens on the key left of
1, logs any key typed while it is closed, writes the same files, autosaves every 12 s): the four test steps and a
two-year run (end year 1938) went through with no key outside the open console, a reused dump file name was
detected, a deliberately skipped autosave was corrected from the dump's date (the count said January 1937, the dump
said 1 February; the end step then came on 1 January 1938 exactly), and the window was brought back to the front
after another window took the focus just before a January step. If the window cannot be brought forward within
about a minute, the step is tried again on the next autosave.

**Test run on the game, 2026-12-01** (revision `0fd124c5`, `-Test`, 1 January to 6 May 1936): all four steps went
through, each with its check. Found: autosave **does** run in `observe` mode, monthly; the game writes
`autosave_temp.hoi4` first and `autosave.hoi4` a few seconds later (both scripts now ignore the temporary file);
the game accepts the keys; every `timer_dump` gets a new name (`timer_dump_<guid>.txt`); `gamestate_timer on`
creates an empty `gametimer_*.tsv` that `off` fills. The first steps came 4 to 5 in-game days after the autosave
(about 2 s of typing at speed 5). Between `timer_dump` and `timer_restart` the game ran on and about two in-game
days of timer rows were lost (one dump ended 1936-03-05 23:00, the next began 1936-03-08 02:00), so the autopilot
now pauses (`gamespeed 0`) before the dump and resumes (`gamespeed 5`) after; checked on the stand-in only.

Before both runs: screen saver off and no automatic lock (a locked screen takes no keys); Windows Update paused for
a day (a restart would end the run); other heavy programs closed. Keep the window size and camera as they are.

*Test run (about 10 minutes, watch it).*

1. Open two PowerShell windows in the ClauseFree folder. In the first:

   ```powershell
   powershell -ExecutionPolicy Bypass -File oracle\tools\profile_sampler.ps1 -OutDir profile_P1b_test
   ```

   In the second:

   ```powershell
   powershell -ExecutionPolicy Bypass -File oracle\tools\p1b_autopilot.ps1 -OutDir profile_P1b_test -Test
   ```

   Both wait for the game (the sampler for 10 minutes, the autopilot for 30).
2. Start the game with no mods; a new 1936 game, any country; stay paused. Console: `observe`,
   `gamestate_timer on`, `timer_restart`, `profile`, `gamespeed 5`. **Close the console** and do not touch the
   mouse or keyboard.
3. Within a few in-game months the autopilot opens the console four times by itself: `profile`; `gamespeed 0`,
   `timer_dump`, `timer_restart`, `profile`, `gamespeed 5`; `profile`; `gamespeed 0`, `timer_dump`,
   `gamestate_timer off`. The second window
   prints a "check ok" line after each and "END" at the end; the game then stands paused.
4. If nothing happens after three in-game months, or a line says `STOP KEYS` or `SKIP`, note what the screen shows.
   Close the game (both scripts stop) and send back the `profile_P1b_test` folder.

*Long run (after a good test).* The same, with `-OutDir profile_P1b` in both commands and **without** `-Test` for
the autopilot. Then leave. At the end the game stands paused on 1 January 1946 (the second window says "END");
write down the date, close the game, send back the `profile_P1b` folder. If the autopilot stopped early (`STOP KEYS`),
the sampler's data and the files written until then are still good.

Checks on the result: `timer_dump` files should cover the whole run without gaps; the number of autosaves in
`autosaves.csv` should match the number of months.

**Long run, 2026-12-01**: from 1 January 1936 until a power cut in February 1944 (64 minutes of wall time). The
autopilot did every step with its check and never corrected its count; the eight `timer_dump` files are contiguous
(no hour lost); 97 autosaves for 97 months; nine January profiles. The cut lost the `gamestate_timer` file, the timer
rows from 2 January 1944 on and the last sample (NUL bytes at the end of the two CSV files). Results:
`docs/PROFILING.md`, "P1b".

### O10: state supply and division supply use (milestone M8)

Question: how much supply a state gives (the wiki's formulas conflict with each other), and what a division asks
for. Method: supply map mode (F4) tooltips of provinces, read from screenshots.

**Done 2026-12-11** (game 1.20.1, rev `0fd124c5`, all DLC, new 1936 game as Germany, paused, `m1_window.ps1`
alone; `settings.txt` copied before and restored after, compared equal; the `savegame` of the start was moved to
the Recycle Bin). Plain-text save (`save_as_binary=no`) of the start: every division has
`army_current_supply_ratio=72` and `max_supply` 108 (974 divisions), 156 (242) or 72 (2); the save holds no state
supply, only these and `supply_node` / `rail_way` buildings. Results: `docs/CANON.md`, "State supply".

- The tooltip shows supply of the player's own country and its allies only: provinces of other countries give just the
  "Ctrl + Alt + click" hint. Console `tag <TAG>` then `goto_province <id>` and a mouse move onto the province gets
  around that (Iceland, Sichuan).
- The tooltip also lists a "Base value" line for states with `local_supplies` (Pommern 0.60, WestPrussen 1.40 = 3.0 and 7.0 × `SUPPLY_BASE_MULT`).
- Pitfall: **`corner_scrolling=yes` scrolls the camera away while the pointer sits in a corner.** Park the pointer at
  the centre of the window (the tooltip is wanted anyway). `goto_province` needs about 8 s before the shot.
- Shots in `target/o10/` (not committed).

### O11: supply from one hub (milestone M8), first run

**Done 2026-12-11**, same game and start as O10, `m1_window.ps1` alone. Hold Ctrl (`hold 0x1D <ms>` started in the
background, shot taken while it runs) to get "N from province <hub>" lines. Province by `goto_province <id>` with
the pointer on the screen centre; `crop` of the tooltip only. Samples: `oracle/data/o11_hub_samples.tsv`; analysis
in `docs/CANON.md`, "Supply hub flow (partial)"; helper `crates/sim/examples/neighbours.rs` (steps from a hub).

Pitfalls: at the far zoom the icons of buildings and stacks lie under the screen centre and take the pointer (about
40% of the shots had no tooltip); zooming in with `wheel 14` and moving the pointer a little aside helps, but then
the province under the pointer is no longer certain (two shots gave identical numbers). Berlin's own province can
only be read that way. `goto_province` needs 8 to 10 s.

### O12: stored supply of a division, part 1 (milestone M8), interrupted

**Run 2026-12-11** (same game and start as O10, plain-text saves as O5/O8: `save_as_binary=no` copied before and
restored after, `m1_window.ps1 console "savegame"` in a loop). New 1936 game as Germany, paused at 12:00; the
provinces 6334 and the ten of state 53 set to FRA with `setcontroller`; then 14 hourly saves at speed 1 and 30 saves
about 10 hours apart at speed 3, up to 18 January 03:00 (`oracle/tools/save_supply.awk` prints each division's
`army_current_supply_ratio`, `supply_gain`, `max_supply`, organisation and location).

Result: `docs/CANON.md`, "Stored supply"; series `oracle/data/o12_stored_supply.tsv`; test `stored_supply_o12`. All 30
German divisions follow one series, including the three in provinces of a state controlled by FRA at peace.

**Part 2, not done** (the run stopped with a power cut, and the maintainer asked not to resume it): put a country
at war with another (the diplomacy window: right click on a province of the country, then its war button;
`no_wargoal` first) and cut divisions off (`setcontroller` of their provinces to the enemy) to see how the stored hours
fall, what the organisation, its cap, the speed and the strength do, and at which stored level the penalties begin.
Pitfalls found: the hourly saves cost about 60 MB each (45 saves, 2.6 GB: move them to the Recycle Bin); a save of
the same game hour overwrites the earlier one; the console needs no pause for `savegame`.
