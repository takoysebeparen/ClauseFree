# Milestone M4: land combat, verified by the oracle

Goal (from `ROADMAP.md`): land combat reproduces measured results from the original within documented tolerances,
and the oracle workflow is established. This file is the working plan; facts move to `CANON.md` as they are
verified.

## What "reproduces" means

Combat is random, so single battles are not compared. The original's `combat_analyzer` console command runs a battle
many times and prints averages (see `oracle/README.md`, O2). We run the same battle the same number of times with
different seeds and compare the averages: battle duration, winner, strength and organisation lost on each side. A
result agrees when our mean is within the combined statistical error (initially: 3 standard errors) of the
original's mean. O2 showed that the original prints means only (wins, organisation damage, manpower and equipment
lost per side, duration), so its spread is measured from repeated batches (O2b, done: one battle varies by about 21 h); the tolerance
is 3 combined standard errors of the 1000-run means (`CANON.md`), about ±4 h for the duration.
First reference (O2): 6 infantry against 6 infantry on plains, the attacker loses every time, ≈ 27.5 days.

## Sources so far

The community wiki pages "Land battle" and "Division" (read 2026-11-21; "Land battle" is tagged for version 1.15)
describe the mechanics below. Every number they quote that names a define was checked against
`common/defines/00_defines.lua` of revision `8873ec77`, and all of them exist with the quoted values. The *rules*
that use those numbers are still wiki-only until an oracle scenario confirms them.

| Rule (wiki) | Define (present in 1.20 files) |
|---|---|
| Attacks per hour = random-round(effective attack / 10); defenses = random-round(defense or breakthrough / 10); both reset each hour | (none quoted for the 10) |
| Hit chance 10% while the target has defenses left, 40% when it has none; each attack uses up one defense | `BASE_CHANCE_TO_AVOID_HIT = 90`, `CHANCE_TO_AVOID_HIT_AT_NO_DEF = 60` |
| Damage per hit: strength 1d2 × 0.06, organisation 1d4 × 0.053 | `LAND_COMBAT_STR_DICE_SIZE`, `LAND_COMBAT_ORG_DICE_SIZE`, `LAND_COMBAT_STR_DAMAGE_MODIFIER`, `LAND_COMBAT_ORG_DAMAGE_MODIFIER` |
| Unpierced armor: organisation die 1d6 | `LAND_COMBAT_ORG_ARMOR_ON_SOFT_DICE_SIZE = 6`, `LAND_COMBAT_STR_ARMOR_ON_SOFT_DICE_SIZE = 2` |
| Damage reduction by piercing/armor ratio | `PIERCING_THRESHOLDS = {1, 0.75, 0.5, 0}`, `PIERCING_THRESHOLD_DAMAGE_VALUES = {1, 0.8, 0.65, 0.5}` |
| Defender's side uses Defense, attacker's side Breakthrough | |
| Effective attack = soft × (1 − hardness) + hard × hardness | |
| Damage output scales with own strength, in steps of 10% | |
| Targeting: engagement width = 2 × own width; 35% of attacks (+ coordination) go to a priority target | `ENGAGEMENT_WIDTH_PER_WIDTH = 2`, `DAMAGE_SPLIT_ON_FIRST_TARGET = 0.35`, `SOFT/HARD_ATTACK_TARGETING_FACTOR` |
| Reserves join with 2% per hour | `REINFORCE_CHANCE = 0.02` |
| Over-width penalty 1% per %, joining stops past 33% | `COMBAT_OVER_WIDTH_PENALTY`, `COMBAT_OVER_WIDTH_PENALTY_MAX` |
| Stacking penalty 2% per division over 5 (+3 per extra direction) | `COMBAT_STACKING_START/EXTRA/PENALTY` |
| Night −50% | `BASE_NIGHT_ATTACK_PENALTY` |
| Experience factor 25% per level step | `EXPERIENCE_COMBAT_FACTOR` |
| Shortest battle 4 hours | `COMBAT_MINIMUM_TIME = 4` |
| HP lost → equipment lost × 0.7 | `EQUIPMENT_COMBAT_LOSS_FACTOR` |
| Division armor/piercing = 40% highest battalion + 60% average | `ARMOR_VS_AVERAGE = 0.4` |
| Division organisation = average of battalions; hardness = average (wiki says: of line battalions) | |

Not described precisely anywhere yet (must come from the oracle): when a division retreats (organisation threshold),
how tactics are picked and when phases change, what "night" means in hours, how the battle ends, how random rounding
works, whether combat order within an hour matters.

## Steps

1. **Oracle O2 and O3** (done 2026-11-22, see `oracle/README.md` and `CANON.md`): output format of `combat_analyzer`; stats
   the game shows for a known template.
2. **Division stats** (`sim::division`): battalion stats from equipment and sub-unit modifiers; division stats by the
   wiki's aggregation rules. Compare with O3. Technology and doctrine modifiers wait for the script layer (M5): until
   then the comparison uses countries and templates where they can be accounted for by hand, and the difference is
   documented.
3. **One-on-one combat** (`sim::land_combat`): the hourly loop above for one attacker against one defender in one
   province, no terrain, no tactics, no reserves. Compare with `combat_analyzer` on the same pair. **First version
   written** (2026-11-22): same winner as O2, duration and losses off by 7–60% (`CANON.md`); O2d (division sizes) is to locate the
   difference before anything is tuned. **Closed with a documented error** (2026-12-01, oracles O2b–O2j, twelve
   battles): `Guesses::best_fit` (fitted, not the default) is within about 2–8% for green and trained divisions; open
   are experienced divisions (15–20%: they are stronger in the original than the shown ±25% per level gives) and the
   one-battalion battle (`CANON.md`, "Land combat resolution"). Later steps compare changes against this baseline.
4. Add, one at a time and each with its own oracle scenario: terrain and rivers (**in progress**: modelled as
   `Setup::terrain` and `Setup::river`, oracle O4 ready), multiple divisions and targeting,
   reserves and width, tactics and phases, night, entrenchment and planning, armor and piercing, experience,
   retreat and the end of battle.
5. Record each confirmed rule in `CANON.md` with the scenario id; mark M4 done when the scenarios of step 4 agree.

Out of scope for M4: air support, supply, attrition, movement between provinces (needed for real fronts; they get
their own milestones or come with M8). Since 2026-12-07 the one-on-one model runs inside the world, hour by hour
(`sim::battle`, `docs/M8_SLICE.md`); the steps of step 4 above now apply to those battles.
