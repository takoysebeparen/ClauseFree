// The ClauseFree map: terrain, water and country colours, drawn per screen pixel.
//
// Written for ClauseFree from the facts in docs/CANON.md ("Map rendering", "Country colours over the terrain");
// every number comes in through `params` from the Rust side, where its source is documented. The CPU painters in
// crates/render (terrain.rs, overlay.rs) compute the same at one texel per map pixel; this shader adds the full
// resolution atlas, mip levels and the camera-dependent country fill.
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

struct FragmentInput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
}

const NO_TILE: u32 = 255u;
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
    return vec4(for_srgb_surface(shown), 1.0);
}
