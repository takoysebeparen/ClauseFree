# Milestone M6: map parity

Goal (from `ROADMAP.md`): map rendering visually matches the original at all zoom levels. This file is the working
plan; facts move to `CANON.md` as they are verified.

## What "matches" means

The comparison is by eye, as a player would see it, backed by screenshots taken the same way in both programs:

- same window size, same in-game date, same map mode, same interface hidden;
- the camera placed on a named province with the console (`goto_province <id>`, listed in
  `documentation/console_commands_documentation.md`) and at a recorded zoom level;
- screenshots of the original and of ClauseFree side by side, plus a per-pixel difference image.

The maintainer's judgement on the side-by-side pair is the acceptance test ("indistinguishable to the eye"). A numeric
difference score is recorded with each pair so that regressions are visible, but no score threshold is the target by
itself. How to put the original's camera at an exact, repeatable height is not known yet (see open questions).

## Rules for sources (maintainer decision, 2026-12-01)

- Map files (`map/`, `map/terrain/`, `gfx/`), `common/terrain/`, `common/defines/00_graphics.lua` and the shipped
  `documentation/` are data and are read freely.
- The shipped shader files (`gfx/FX/*.shader`, `*.fxh`) may be **read for facts only**: which textures are used,
  what a channel means, a numeric parameter. Their code and its structure are **not** copied or translated; our
  shaders are written from scratch and checked against screenshots. Every fact taken from a shader file is recorded
  in `CANON.md` with the file it came from. (Also in `CONTRIBUTING.md`.)
- No game file is committed (textures, bitmaps, screenshots of the original included); tests read the game from
  `HOI4_DIR` and skip without it.

## Inputs (game 1.20.1.0, rev `0fd124c5`)

`map/default.map` names the map files. Sizes below were read from the file headers.

| File | Content | Format |
|---|---|---|
| `provinces.bmp` | one colour per province; colour → id in `definition.csv` | 5632 × 2048, 24 bit |
| `heightmap.bmp` | height | 5632 × 2048, 8 bit, grey palette (index = grey level) |
| `terrain.bmp` | graphical terrain index; `common/terrain/00_terrain.txt`, block `terrain = { ... color = { index } texture = n }` maps it to an atlas tile | 5632 × 2048, 8 bit palette |
| `rivers.bmp` | river pixels by palette index; `NDefines` `RIVER_*_INDEX` give small/large ranges | 5632 × 2048, 8 bit palette |
| `trees.bmp` | tree density/type by palette index; `default.map` `tree = { 3 4 7 10 }` lists the indices that count as trees | 1650 × 600, 8 bit palette |
| `cities.bmp` | city density | 5632 × 2048, 8 bit palette |
| `world_normal.bmp` | normal map | 2816 × 1024, 24 bit (half size) |
| `map/terrain/*.dds` | terrain atlas and normals, colour map, water colour, border textures, river surface, snow, mud, ice, fog | DDS, 3 detail levels (`_0/_1/_2`) |
| `seasons.txt` | seasonal colour grading (`hsv_*`, `colorbalance_*` per season) | script |
| `00_graphics.lua` | camera, border width, gradient borders, map mode transparency, railway/weather cut-offs | Lua defines |

Not yet looked at: `gfx/map/` (none in this installation), `gfx/mapitems`, `gfx/entities` and `gfx/models` (trees,
cities, units), `interface/` map-mode sprites.

## Steps

1. **Headless map raster (`crates/map`).** Read the bitmaps above through the VFS with typed errors and no panics:
   province id per pixel (unknown colours and provinces with no pixels reported), height, terrain index, river index,
   tree index, normals. Province borders from the id grid: every pair of 4-neighbour pixels with different ids, with
   the number of contact pixels. Pairs across the left/right edge are kept separately, because whether the map wraps
   horizontally is to be confirmed in the original. No GPU, no Bevy; usable by `sim` (adjacency, rivers on borders)
   and by the renderer. Tests: synthetic bitmaps for every format branch, and the real map when `HOI4_DIR` is set.
   **Done 2026-12-01** (`crates/map`). Measured on rev `0fd124c5`: all seven bitmaps decode; the five full-size
   layers are 5632 × 2048; the heightmap palette is the identity grey ramp (index = grey level); 13 414 provinces in
   `definition.csv`, 13 413 on the map (only province 0, black, terrain `unknown`, has no pixels); no pixel of an
   unknown colour; 39 629 borders with 910 976 pixel edges, plus 86 pairs across the left/right seam. The border
   count, edge total and seam count were reproduced by an independent script (numpy) on the same file.
2. **Political map in a window (`crates/render`, `crates/app`, Bevy).** Flat map: province colour from the owner's
   country colour (start date ownership from `data`), sea and lakes in a plain colour for now, province / state /
   country borders, camera pan and zoom, horizontal wrap if confirmed. This is the first thing a player sees and the
   base for all other layers. Not yet compared with the original.
   **Done 2026-12-01** (`crates/render`, `crates/app`, binary `clausefree`). The map is painted on the CPU
   (`render::paint`, headless and tested) and shown as one sprite in a Bevy 0.20 window: wheel zooms at the cursor
   (closest zoom 16 screen pixels per map pixel, furthest = whole map), left/middle drag and arrows/WASD pan, Escape
   quits. Horizontal wrap added 2026-12-02, after oracle M1 confirmed it (see step 3). Ownership is the undated state history (`sim::World`); at the 1936
   start 10 154 of 10 155 land provinces have an owner (the exception is placeholder province 0), no province is in
   two states. Sea, lake, unowned land and border colours are **placeholders** (`render::PoliticalStyle`); borders
   are one map pixel wide, so they look blocky when magnified (smooth borders are step 6).
   Automation: `tools/map_screenshots.ps1` builds the binary, exports the full map (`--export`) and takes the
   window screenshots below (`--screenshot`, the window closes itself), into `target/m6/`. Checked by eye on the
   1936 start: country shapes and colours as expected (e.g. Germany with East Prussia, Czechoslovakia, Poland).

   | View | Arguments (window 1600 × 900) |
   |---|---|
   | `world` | none (whole map fits) |
   | `europe_x2` | `--focus 6377 --scale 0.5` |
   | `europe_x8` | `--focus 6377 --scale 0.125` |
   | `dateline` | `--focus 1135 --scale 1` (the east-west seam; compare `wrap_dateline_terrain.png`) |
3. **Oracle procedure for screenshots (O-M1).** Find a repeatable way to place the original's camera (candidates:
   `goto_province`, `debug_lockcamera`, `cameraclamp`, `debug_zoom`; camera defines in `00_graphics.lua`). Take the
   reference set: about 5 places × 3 zoom levels (closest, middle, furthest) × 2 map modes (terrain, political).
   **First set done 2026-12-02** (one place, Hanover; procedure, settings and pitfalls in `oracle/README.md`, M1):
   wheel steps counted from fully zoomed out and `goto_province` give a repeatable camera. Findings that change the
   plan:
   - The map **wraps** east-west (Kamchatka and Alaska side by side). Our renderer must wrap too.
     **Done 2026-12-02**: the window draws three copies of the map side by side and keeps the camera centre
     within one map width (`app::view::wrap_x`), so panning never ends east or west; north-south the view stays
     on the map. Fully zoomed out the map width fills the window, as in the original (before: the whole map fitted,
     which on a wide window left the sides black). The political painter draws borders across the seam (last
     column against the first) and the terrain painter samples the colour maps around it. Checked by eye on
     window screenshots at province 1135 (`dateline` view, both modes, scale 1 and 0.125): Kamchatka and Alaska
     side by side, no line or gap at the seam. Panning across the seam with the mouse or keys in a live window
     was **not** checked by eye (same camera code as the screenshots, covered by unit tests only). Not copied:
     the straight north-south line the original shows in the sea at the seam.
   - The original's **terrain map mode is not a bare terrain map**: country colours stay on top except at the closest
     zooms, where both modes fade the colour out. Our `--mode terrain` (no political colour) therefore has no
     counterpart in the original; it is the layer under the overlay. The comparison pairs should be political
     overlay over terrain, as the game shows.
   - The camera is tilted (perspective), not top-down; fully zoomed out the map fills the window width inside a
     metal frame with the logo, and the night side is darkened.
   - Close up the original draws 3D cities, factories, railways, trains and soldiers (step 7).
   Side-by-side pairs: `target/m6/compare/` (made by hand, not yet by `tools/map_screenshots.ps1`).
4. **DDS loader.** Read the block-compressed textures in `map/terrain/` (format detected from the header, typed
   errors). A crate is chosen then; the choice is recorded here.
   **Done 2026-12-02**: own decoder, crate `dds` (no dependency), written from the public description of the DDS
   header and the BC1/BC3 blocks: DXT1, DXT5, masked 16/24/32-bit, all mip levels; cube maps, volumes and `DX10`
   headers are reported as unsupported. All 60 textures of `map/terrain` decode (the 2 cube maps are skipped); the
   decoded atlas shows its 16 terrain tiles correctly by eye.
5. **Terrain.** Atlas tiles chosen by `terrain.bmp` through the graphical-terrain table (now deferred in
   `data::terrain`), normal map, colour map, heightmap relief, water and coasts, rivers, seasonal grading.
   **First version 2026-12-02** (`data::terrain::GraphicalTerrain`, `render::terrain`; facts and guesses in
   `CANON.md`, "Map rendering"). Painted on the CPU at one atlas texel per map pixel, in parallel (0.14 s for the
   whole map on 12 threads, release build); `clausefree --mode terrain` (the default; M switches to political). By
   eye: deserts, forests, mountains with relief, shallow and deep water look like the game's terrain from middle
   and far zoom. Close up (×8) it is blocky: the original samples the full-resolution atlas per screen pixel and
   blends neighbouring tiles, which needs a GPU shader (next). Not yet: rivers, snow/mud, water surface effects,
   lighting as in the game.
   Screenshots: `tools/map_screenshots.ps1` now takes every view in both modes (`terrain_*`, `political_*`).
   **Country colours over the terrain, 2026-12-02** (`render::overlay`, `clausefree --mode overlay`, now the
   default view; M cycles overlay → terrain → political). As the original: the owner's colour is full on the
   country's edge and coasts and fades over a band of 5 to 6 map pixels to 0.4 inside (the value with the camera
   at its highest), distances by an exact Euclidean distance transform that wraps east-west. Numbers from
   `NGraphics.GRADIENT_BORDERS_*` and the gradient border constants of the shaders; the guesses (country size,
   linear fade, one zoom level) are in `CANON.md`, "Country colours over the terrain". Compared by eye with the
   original's political mode at three zooms (`target/m6/overlay/pair_*.png`): the narrow strong edge and the even
   interior match; the original is paler (snow, not drawn yet) and darker on the night side, and close up it keeps
   almost no fill (needs the GPU shader). The screenshot script takes the `overlay_*` views too.
   **GPU map shader, 2026-12-02** (`app/src/map.wgsl` and `map_material.rs`; layers prepared headless in `render`:
   `TerrainTextures` with full mip chains, `TerrainInputs::tile_raster`, `overlay::layers`). The window now draws
   all three views per screen pixel: the full-resolution atlas (2048 texels, 32 texels per map pixel) with the
   tiles of the four nearest pixels blended, mip levels (generated where the files have none), linear heights
   and normals, and the country fill fading with the camera height (`overlay::camera_fade`; the camera height of a
   view is a calibrated guess, `CANON.md`). Same look as the CPU painter at middle zoom; close up forests, marshes,
   farmland, mountains and city grids now show as in the original, and the country colour shrinks to a band at
   the edge as in the original (`europe_x8` filled, `europe_max` bare). No visible line at the east-west seam
   (checked at ×8). `--export` still writes the CPU images. Pairs: `target/m6/gpu/pair_overlay_*.png`.
   Differences left: coasts and country edges follow the map pixels (stairs at the closest zoom; the original is
   smooth), no snow, no rivers, no border lines, no tilted camera or day-night shading, no 3D objects.
6. **Borders and map modes.** Border textures (`border_*`), widths from `00_graphics.lua`, gradient borders, the zoom
   at which the political colour fades in and out.
   **Border lines, 2026-12-03** (`render::borders`, headless; drawn by `app/src/map.wgsl`). Facts, guesses and the
   comparison in `CANON.md`, "Border lines". Province, state, country, sea and sea-region lines: chains of pixel
   edges from junction to junction, smoothed, `BORDER_WIDTH` = 1.5 map pixels wide, coloured by the profile of the
   game's border texture across the line and averaged over the screen pixel; province and state lines fade out as
   the view widens (calibrated against oracle M1). The GPU reads the segments from a grid of 8-pixel cells (three
   storage buffers); 35 786 lines, 823 539 segments, built in about 0.5 s (release). Compared with the original's
   shots (`target/m6/borders/pair_*.png`) at `world`, `europe_x2`, `europe_x8` and `europe_max`: the line kinds,
   widths and darkness look close (the assistant's comparison; the maintainer's review is pending); lines are smooth and meet at junctions; lines cross the east-west seam
   without a break (checked at ×8). Not yet: strait markings, the selection outline, shading of the lines. Not
   checked: a live zoom in the window (screenshots only); frame rate not measured.
   **Impassable and demilitarised borders, 2026-12-03** (`render::borders::BorderRules`; `data` now reads a plain
   `set_demilitarized_zone` in state history). Demilitarised states (Rhineland, Moselland, Baden, Danzig, Samoa at
   the 1936 start) are outlined in red on their land borders with the shader's highlight rule and
   `BORDER_COLOR_DEMILITARIZED_*`; the outline matches the original's place and width, but our red is about half
   as bright (measured, not explained, `CANON.md`). Impassable borders (adjacency pairs, outlines of impassable
   states) use `border_impassable`. Shots: `target/m6/borders2/`.
   **Oracle M2, 2026-12-03** (`oracle/README.md`): impassable borders sit where ours do (adjacency pairs and the
   outlines of impassable states; between two impassable states a country line), but the original's are thinner
   and lighter with a tick pattern; demilitarised lines also run between adjacent demilitarised states, as ours;
   the red pulses strongly (R about 161 to 230), ours is static and darker. Next for borders: strait crossings
   (red dashes over the Danish straits), the pulse, the impassable pattern.
   **Strait crossings, 2026-12-03** (`render::straits`; `CANON.md`, "Strait crossings"): the `sea` adjacencies
   without a rule drawn as rows of `strait.dds` dashes between the two coasts, 148 on 1.20, sizes calibrated on the
   oracle shots; placement and size look like the original's at `europe_x8` and close up, the colour is darker
   (unexplained, as the demilitarised red). Shots: `target/m6/borders4/`.
   **Demilitarised pulse and red, 2026-12-03** (oracle M3, `CANON.md`, "Border lines"): the highlight pulses as the
   shader says, `sin(2.5 × seconds)` (timed on the original: 2.50 rad/s); `--time <seconds>` holds the clock (shots
   hold it at 0). The original's bloom pass was suspected for its lighter red and ruled out (same red with
   `draw_bloom=no`); what fits the measurements is blending the highlighted strip in linear light, now done for the
   demilitarised lines only. Our red now goes from about R 133 to 189 over the pulse; the original's band is still
   narrower. Shots: `target/m6/pulse/`. The pulse was checked in screenshots at three fixed times, not watched
   live in the window.
   **Oracle M4, 2026-12-04** (`oracle/README.md`; `CANON.md`, "Border lines", "Strait crossings"): close up and
   without rain or snow, the original's plain lines fit blending in linear light (ours still blend stored values,
   so they are too dark over light ground), and its strait dashes are nearly opaque light red, unlike ours.
   **Linear-light lines and measured dashes, 2026-12-04**: every border kind is now composited in linear light, and
   the strait dashes keep the texture's shape in the measured colour (148, 72, 99) at opacity 0.85 (calibrated
   guesses, `CANON.md`). Shots: `target/m6/lines5/` (pairs with oracle M4). Checked in screenshots, not watched
   live.
7. **Map objects.** Trees and cities (meshes in `gfx/`), map names, railways and supply, weather, fog of war.
8. **Parity pass.** Every reference pair from step 3 reviewed by the maintainer; differences fixed or recorded in
   `CANON.md` as accepted.

Steps 1–2 are the slice for the first showable result (`ROADMAP.md`); 3 starts as soon as 2 can make a screenshot.

## Deferred (paused 2026-12-06)

The maintainer decided to build the playable slice (M8) first and polish the map afterwards (`ROADMAP.md`,
"Current priority"). The map is good enough to play on. These items wait until the skeleton plays; each is a known
difference from the original, not a closed question:

- Impassable borders: the original's are thinner and lighter with a tick pattern (oracle M2); ours are plain.
- Smooth coasts and country edges at close zoom (ours are blocky when magnified).
- Snow, mud, fog and haze; the night side and day-night (the strait dash colour follows it).
- Camera: the zoom per wheel step; our closest zoom is farther than the original's.
- Line colour: the remaining darkening over dark ground (tone curve?), the opaque core of the country line, the
  narrower lines at 28 steps, the source of the strait dash colour (open questions below).
- Step 7 (map objects) and step 8 (parity pass with the maintainer's review).
- Not checked live in the window: zoom fade, the pulse, dragging across the seam; frame rate not measured.

## Open questions

- ~~Does the map wrap horizontally?~~ Yes (oracle M1). ~~The straight north-south line seen in the sea at the
  seam?~~ Sea and sea-region borders lying on the map's first column (step 6).
- ~~How to set an exact camera height in the original?~~ Wheel steps from fully zoomed out (oracle M1). Open: the
  camera height and tilt each step corresponds to, so that our camera can be made the same rather than matched by
  eye.
- At which camera heights the original switches between its zoom levels (terrain detail, political colour, map
  names). `00_graphics.lua` has several `*_CAMERA_*` cut-offs; which ones drive the map look is to be measured.
- What the three detail levels `_0/_1/_2` of each texture are (graphics settings or zoom levels).
- The last wheel steps zoom far more than the earlier ones: the strait dashes are about 5 times larger at 32 steps
  than at 28 (oracle M2), so the original's closest zoom is about 28 screen pixels per map pixel at Denmark, more
  than our closest (`MAX_MAGNIFICATION` = 16). M1's "`europe_max` is about our `--scale 0.0625`" is therefore too
  coarse; to be measured with the camera.
- ~~Why the original's red overlays are much lighter than their textures and colours blended by alpha?~~ For the
  demilitarised highlight: blending in linear light (oracle M3); not bloom. ~~Do all lines and the strait dashes
  blend that way?~~ The plain lines do (oracle M4); the strait dashes are nearly opaque light red whose colour does
  not come from `strait.dds` as shipped (oracle M4; source not known). Open: why the original's lines are narrower
  than our model of their textures at 28 steps; why its lines are darker still over dark ground (a tone curve over
  the whole picture?); why the country line's core is opaque.
