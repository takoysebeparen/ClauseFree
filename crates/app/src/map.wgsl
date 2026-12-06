// The ClauseFree map: terrain, water, country colours and border lines, drawn per screen pixel.
//
// Written for ClauseFree from the facts in docs/CANON.md ("Map rendering", "Country colours over the terrain");
// every number comes in through `params` from the Rust side, where its source is documented. The CPU painters in
// crates/render (terrain.rs, overlay.rs) compute the same at one texel per map pixel; this shader adds the full
// resolution atlas, mip levels, the camera-dependent country fill and the border lines (render::borders).
//
// Map position: x grows east, y grows south, in map pixels (the province bitmap's pixels); world origin at the map
// centre with y up, as in crates/app/src/view.rs.

struct MapParams {
    // map width, map height, terrain tile period in map pixels, atlas tiles per side
    map: vec4<f32>,
    // colour map overlay strength, water colour lightness, water level (heightmap 0..255), heightmap units per world unit
    terrain: vec4<f32>,
    // sea floor fade start and end (world units), sea floor repeat in map pixels, relief strength
    water: vec4<f32>,
    // direction towards the sun (east, up, north), normalised; w unused
    sun: vec4<f32>,
    // view mode (0 overlay, 1 terrain, 2 political), country colour fade, unused, unused
    view: vec4<f32>,
    // border line width (map pixels), segment grid cell size (map pixels), grid columns, grid rows
    borders: vec4<f32>,
    // province line opacity, state line opacity, lines on (1) or off (0), demilitarised pulse as a position among
    // the pulse steps (0 = the sine at -1 .. steps - 1 = the sine at 1; render::borders::pulse_step_position)
    lines: vec4<f32>,
    // sea crossing width (map pixels), number of crossings, unused, unused
    straits: vec4<f32>,
}

@group(2) @binding(0) var<uniform> params: MapParams;
@group(2) @binding(1) var tiles: texture_2d<u32>;
@group(2) @binding(2) var heights: texture_2d<f32>;
@group(2) @binding(3) var heights_sampler: sampler;
@group(2) @binding(4) var normals: texture_2d<f32>;
@group(2) @binding(5) var normals_sampler: sampler;
@group(2) @binding(6) var atlas: texture_2d<f32>;
@group(2) @binding(7) var atlas_sampler: sampler;
@group(2) @binding(8) var colormap: texture_2d<f32>;
@group(2) @binding(9) var colormap_sampler: sampler;
@group(2) @binding(10) var water_colormap: texture_2d<f32>;
@group(2) @binding(11) var water_colormap_sampler: sampler;
@group(2) @binding(12) var underwater: texture_2d<f32>;
@group(2) @binding(13) var underwater_sampler: sampler;
@group(2) @binding(14) var owner: texture_2d<f32>;
@group(2) @binding(15) var owner_sampler: sampler;
@group(2) @binding(16) var depth: texture_2d<f32>;
@group(2) @binding(17) var depth_sampler: sampler;
@group(2) @binding(18) var political: texture_2d<f32>;
@group(2) @binding(19) var political_sampler: sampler;
@group(2) @binding(20) var<storage, read> segments: array<vec4<f32>>;
@group(2) @binding(21) var<storage, read> cell_offsets: array<u32>;
@group(2) @binding(22) var<storage, read> cell_entries: array<u32>;
@group(2) @binding(23) var profiles: texture_2d<f32>;
@group(2) @binding(24) var<storage, read> straits: array<vec4<f32>>;
@group(2) @binding(25) var strait_texture: texture_2d<f32>;
@group(2) @binding(26) var strait_sampler: sampler;

struct FragmentInput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
}

const NO_TILE: u32 = 255u;
// Line kinds, in drawing order (render::borders::LineKind::ALL).
const LINE_KINDS: u32 = 8u;
const KIND_PROVINCE: u32 = 0u;
const KIND_STATE: u32 = 1u;
// The highlighted (demilitarised) kinds: the last two. Their pulse steps follow the kinds' rows in `profiles`, one
// block of steps per highlighted kind, in this order.
const FIRST_HIGHLIGHTED: u32 = 6u;
const HIGHLIGHTED_KINDS: u32 = 2u;
const FAR_AWAY: f32 = 1.0e9;
const GAMMA: f32 = 2.2;

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3(0.0)), vec3(GAMMA));
}

fn to_gamma(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3(0.0)), vec3(1.0 / GAMMA));
}

// The window surface is sRGB: what we write is encoded with the sRGB curve on the way out. To show the value `c`
// as the stored byte c × 255 (as the CPU painters' PNGs do), write its sRGB-decoded value.
fn for_srgb_surface(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3(0.0), vec3(1.0));
    let low = x / 12.92;
    let high = pow((x + 0.055) / 1.055, vec3(2.4));
    return select(high, low, x <= vec3(0.04045));
}

// "Overlay" blend of `over` onto `base`, per channel.
fn overlay_blend(base: vec3<f32>, over: vec3<f32>) -> vec3<f32> {
    let low = 2.0 * over * base;
    let high = 1.0 - 2.0 * (1.0 - over) * (1.0 - base);
    return select(high, low, over < vec3(0.5));
}

// Atlas colour of map pixel `pixel` (integer position, already wrapped), at position `in_tile` (0..1) inside a
// tile, with its weight in the blend in `.a`: 1 for land, a tiny weight for water (its tile is never seen on its own:
// a coast must not take on the sea pixels' tile).
fn tile_colour(pixel: vec2<i32>, in_tile: vec2<f32>, grad_x: vec2<f32>, grad_y: vec2<f32>) -> vec4<f32> {
    let tile = textureLoad(tiles, pixel, 0).r;
    let per_side = u32(params.map.w);
    let t = min(tile, per_side * per_side - 1u);
    let corner = vec2(f32(t % per_side), f32(t / per_side));
    let colour = textureSampleGrad(atlas, atlas_sampler, (corner + in_tile) / params.map.w, grad_x, grad_y).rgb;
    let land = textureLoad(heights, pixel, 0).r * 255.0 >= params.terrain.z;
    return vec4(select(colour, vec3(0.5), tile == NO_TILE), select(1.0e-4, 1.0, land));
}

// Running sum of the profile in row `row` of `profiles` from one side of the strip to `v` (0..1 across it), linear
// between the stored samples; 0 before the strip, the whole sum after it.
fn profile_sum(row: u32, v: f32) -> vec4<f32> {
    let last = textureDimensions(profiles).x - 1u;
    let x = clamp(v, 0.0, 1.0) * f32(last);
    let i = min(u32(floor(x)), last);
    let a = textureLoad(profiles, vec2(i, row), 0);
    let b = textureLoad(profiles, vec2(min(i + 1u, last), row), 0);
    return mix(a, b, x - f32(i));
}

// Mean of line kind `kind`'s profile between `v0` and `v1` across the strip, times `scale`: colour × alpha in .rgb,
// alpha in .a. A highlighted kind pulses: its profile is blended between the two pulse steps around `params.lines.w`
// when the steps are present (otherwise its own row holds the pulse's mean).
fn profile_mean(kind: u32, v0: f32, v1: f32, scale: f32) -> vec4<f32> {
    let rows = textureDimensions(profiles).y;
    let steps = select(0u, (rows - LINE_KINDS) / HIGHLIGHTED_KINDS, rows > LINE_KINDS);
    if kind < FIRST_HIGHLIGHTED || steps < 2u {
        return (profile_sum(kind, v1) - profile_sum(kind, v0)) * scale;
    }
    let position = clamp(params.lines.w, 0.0, f32(steps - 1u));
    let step = min(u32(floor(position)), steps - 2u);
    let first = LINE_KINDS + (kind - FIRST_HIGHLIGHTED) * steps + step;
    let low = profile_sum(first, v1) - profile_sum(first, v0);
    let high = profile_sum(first + 1u, v1) - profile_sum(first + 1u, v0);
    return mix(low, high, position - f32(step)) * scale;
}

// Grid cell (column, row) of the map position `p` (x wrapped into the map, y clamped).
fn grid_cell(p: vec2<f32>) -> vec2<u32> {
    let size = params.map.xy;
    let x = p.x - floor(p.x / size.x) * size.x;
    let y = clamp(p.y, 0.0, size.y - 1.0);
    let cell = params.borders.y;
    let limit = vec2(u32(params.borders.z) - 1u, u32(params.borders.w) - 1u);
    return min(vec2(u32(x / cell), u32(y / cell)), limit);
}

// The sRGB curves (stored value <-> linear light), for the lines composited in linear light.
fn srgb_decode(c: vec3<f32>) -> vec3<f32> {
    return for_srgb_surface(c);
}

fn srgb_encode(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3(0.0), vec3(1.0));
    let low = x * 12.92;
    let high = 1.055 * pow(x, vec3(1.0 / 2.4)) - 0.055;
    return select(high, low, x <= vec3(0.0031308));
}

// Draws the border lines over `colour` (gamma values) at map position `pos` (wrapped), where one screen pixel covers
// `footprint` map pixels. For each line kind the nearest segment within reach decides the signed distance from the
// line; the profile of that kind is averaged over the screen pixel across the line (so a line thinner than a pixel
// stays continuous and faint) and laid over the colour by its alpha. The profiles are in linear light and are laid
// over in linear light (oracle M3 for the demilitarised highlight, oracle M4 for the plain lines).
fn draw_lines(colour: vec3<f32>, pos: vec2<f32>, footprint: f32) -> vec3<f32> {
    let width = params.borders.x;
    let map_width = params.map.x;
    // Segments farther than this cannot touch the pixel. The 2 × 2 cells around it hold every segment that close as
    // long as the reach is at most half a cell.
    let reach = min(0.5 * (width + footprint), 0.5 * params.borders.y);
    var nearest = array<f32, 8>(FAR_AWAY, FAR_AWAY, FAR_AWAY, FAR_AWAY, FAR_AWAY, FAR_AWAY, FAR_AWAY, FAR_AWAY);
    let low = grid_cell(pos - vec2(reach));
    let high = grid_cell(pos + vec2(reach));
    let columns = u32(params.borders.z);
    for (var j = 0u; j < 2u; j++) {
        let row = select(low.y, high.y, j == 1u);
        if j == 1u && high.y == low.y {
            continue;
        }
        for (var i = 0u; i < 2u; i++) {
            let column = select(low.x, high.x, i == 1u);
            if i == 1u && high.x == low.x {
                continue;
            }
            let cell = row * columns + column;
            for (var e = cell_offsets[cell]; e < cell_offsets[cell + 1u]; e++) {
                let entry = cell_entries[e];
                let kind = entry & 7u;
                let s = segments[entry >> 3u];
                let a = s.xy;
                let b = s.zw;
                // The segment may lie past the seam (x unwrapped): move the pixel by whole map widths next to it.
                let p = vec2(pos.x + map_width * round((a.x - pos.x) / map_width), pos.y);
                let ab = b - a;
                let length_sq = dot(ab, ab);
                if length_sq <= 0.0 || kind >= LINE_KINDS {
                    continue;
                }
                let t = clamp(dot(p - a, ab) / length_sq, 0.0, 1.0);
                let distance = length(p - (a + ab * t));
                let side = select(-1.0, 1.0, ab.x * (p.y - a.y) - ab.y * (p.x - a.x) >= 0.0);
                if distance < abs(nearest[kind]) {
                    nearest[kind] = side * distance;
                }
            }
        }
    }

    // Composited in linear light; a pixel no line touches keeps its value exactly.
    var lit = srgb_decode(colour);
    var touched = false;
    for (var kind = 0u; kind < LINE_KINDS; kind++) {
        let d = nearest[kind];
        if abs(d) >= reach {
            continue;
        }
        var opacity = 1.0;
        if kind == KIND_PROVINCE {
            opacity = params.lines.x;
        } else if kind == KIND_STATE {
            opacity = params.lines.y;
        }
        if opacity <= 0.0 {
            continue;
        }
        // Mean of the profile over the pixel: colour × alpha in .rgb, alpha in .a.
        let v0 = 0.5 + (d - 0.5 * footprint) / width;
        let v1 = 0.5 + (d + 0.5 * footprint) / width;
        let mean = profile_mean(kind, v0, v1, width / footprint);
        lit = lit * (1.0 - mean.a * opacity) + mean.rgb * opacity;
        touched = true;
    }
    return select(colour, srgb_encode(lit), touched);
}

// Draws the sea crossings (render::straits) over `colour` (gamma values) at map position `pos` (wrapped): each is a
// quad of `params.straits.x` map pixels across, with the crossing texture repeated a whole number of times along it
// and laid over the colour by the texture's alpha in linear light. The texture is already recoloured to the measured
// colour and opacity (render::straits::styled_texture).
fn draw_straits(colour: vec3<f32>, pos: vec2<f32>, footprint: f32) -> vec3<f32> {
    let width = params.straits.x;
    let count = u32(params.straits.y);
    let map_width = params.map.x;
    var c = colour;
    for (var i = 0u; i < count; i++) {
        let ends = straits[2u * i];
        let repeats = straits[2u * i + 1u].x;
        let a = ends.xy;
        let ab = ends.zw - a;
        let length_sq = dot(ab, ab);
        if length_sq <= 0.0 {
            continue;
        }
        let p = vec2(pos.x + map_width * round((a.x - pos.x) / map_width), pos.y);
        let t = dot(p - a, ab) / length_sq;
        if t < 0.0 || t > 1.0 {
            continue;
        }
        let len = sqrt(length_sq);
        let across = (ab.x * (p.y - a.y) - ab.y * (p.x - a.x)) / len;
        if abs(across) > 0.5 * width {
            continue;
        }
        let uv = vec2(0.5 + across / width, t * repeats);
        let grad = vec2(footprint / width, footprint * repeats / len);
        let texel = textureSampleGrad(strait_texture, strait_sampler, uv, vec2(grad.x, 0.0), vec2(0.0, grad.y));
        if texel.a > 0.0 {
            c = srgb_encode(mix(srgb_decode(c), srgb_decode(texel.rgb), texel.a));
        }
    }
    return c;
}

@fragment
fn fragment(in: FragmentInput) -> @location(0) vec4<f32> {
    let size = params.map.xy;
    // Continuous position (for gradients, which must not jump at the east-west seam) and the wrapped one.
    let unwrapped = vec2(in.world_position.x + size.x * 0.5, size.y * 0.5 - in.world_position.y);
    let pos = vec2(unwrapped.x - floor(unwrapped.x / size.x) * size.x, clamp(unwrapped.y, 0.0, size.y));
    let uv = pos / size;
    let dx = dpdx(unwrapped);
    let dy = dpdy(unwrapped);
    let uv_dx = dx / size;
    let uv_dy = dy / size;

    let political_colour = textureSampleGrad(political, political_sampler, uv, uv_dx, uv_dy).rgb;
    // Stored with the colour multiplied by its alpha, so that filtering towards "no colour" does not darken it.
    let owner_sample = textureSampleGrad(owner, owner_sampler, uv, uv_dx, uv_dy);
    let owner_colour = vec4(owner_sample.rgb / max(owner_sample.a, 1.0e-4), owner_sample.a);
    let band_depth = textureSampleGrad(depth, depth_sampler, uv, uv_dx, uv_dy).r;
    let tint = textureSampleGrad(colormap, colormap_sampler, uv, uv_dx, uv_dy).rgb;
    let water_tint = textureSampleGrad(water_colormap, water_colormap_sampler, uv, uv_dx, uv_dy).rgb;
    let normal_colour = textureSampleGrad(normals, normals_sampler, uv, uv_dx, uv_dy).rgb;
    let height = textureSampleGrad(heights, heights_sampler, uv, uv_dx, uv_dy).r * 255.0;
    let floor_repeat = params.water.z;
    let sea_floor = textureSampleGrad(
        underwater, underwater_sampler, unwrapped / floor_repeat, dx / floor_repeat, dy / floor_repeat
    ).rgb;

    // Atlas: the tiles of the four nearest map pixels, blended bilinearly; water pixels' tiles count only where all
    // four are water.
    let period = params.map.z;
    let texels_per_tile = f32(textureDimensions(atlas).x) / params.map.w;
    let half_texel = 0.5 / texels_per_tile;
    let in_tile = clamp(fract(unwrapped / period), vec2(half_texel), vec2(1.0 - half_texel));
    let grad_x = dx / (period * params.map.w);
    let grad_y = dy / (period * params.map.w);
    let f = pos - 0.5;
    let p0 = floor(f);
    let w = f - p0;
    let width = i32(size.x);
    let last_row = i32(size.y) - 1;
    let x0 = (i32(p0.x) % width + width) % width;
    let x1 = (x0 + 1) % width;
    let y0 = clamp(i32(p0.y), 0, last_row);
    let y1 = clamp(i32(p0.y) + 1, 0, last_row);
    let c00 = tile_colour(vec2(x0, y0), in_tile, grad_x, grad_y);
    let c10 = tile_colour(vec2(x1, y0), in_tile, grad_x, grad_y);
    let c01 = tile_colour(vec2(x0, y1), in_tile, grad_x, grad_y);
    let c11 = tile_colour(vec2(x1, y1), in_tile, grad_x, grad_y);
    let k00 = (1.0 - w.x) * (1.0 - w.y) * c00.a;
    let k10 = w.x * (1.0 - w.y) * c10.a;
    let k01 = (1.0 - w.x) * w.y * c01.a;
    let k11 = w.x * w.y * c11.a;
    let base = (c00.rgb * k00 + c10.rgb * k10 + c01.rgb * k01 + c11.rgb * k11) / max(k00 + k10 + k01 + k11, 1.0e-12);

    // Land: colour map over the tile, then relief shading from the normal map.
    let b = to_linear(base);
    let m = to_linear(overlay_blend(base, tint));
    let n = normalize(vec3(normal_colour.r - 0.5, normal_colour.b - 0.5, normal_colour.g - 0.5));
    let sun = params.sun.xyz;
    let shade = 1.0 + params.water.w * (dot(n, sun) - sun.y);
    let land = (b + (m - b) * params.terrain.x) * shade;

    // Water: tinted, fading into the sea floor where it is shallow.
    let fade_in = clamp(
        (height / params.terrain.w - params.water.x) / (params.water.y - params.water.x), 0.0, 1.0
    );
    let water = mix(to_linear(water_tint) * params.terrain.y, to_linear(sea_floor), fade_in);

    let terrain = to_gamma(select(land, water, height < params.terrain.z));

    // Country colour: full on the edge, fading with depth into the band at the camera's rate.
    let opacity = (1.0 - min(band_depth * params.view.y, 1.0)) * owner_colour.a;
    let countries = mix(terrain, owner_colour.rgb, opacity);

    let mode = u32(params.view.x + 0.5);
    var shown = countries;
    if mode == 1u {
        shown = terrain;
    } else if mode == 2u {
        shown = political_colour;
    }
    // The flat political view has its own one-pixel borders.
    if mode != 2u && params.lines.z > 0.5 {
        let footprint = max(max(length(dx), length(dy)), 1.0e-4);
        shown = draw_lines(shown, pos, footprint);
    }
    if mode != 2u && params.straits.y > 0.5 {
        let footprint = max(max(length(dx), length(dy)), 1.0e-4);
        shown = draw_straits(shown, pos, footprint);
    }
    return vec4(for_srgb_surface(shown), 1.0);
}
