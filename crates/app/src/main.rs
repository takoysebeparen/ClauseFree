//! ClauseFree window: the map, as country colours over the terrain with border lines (as the original shows it), as
//! bare terrain or as the flat political map (`docs/M6_MAP.md`, steps 2, 5 and 6), with the game running on it
//! (`play`, the minimal interface of milestone M8).
//!
//! A developer build, not the game interface. Controls: mouse wheel zooms at the cursor, left or middle mouse button
//! drags the map, arrow keys / WASD pan (the map wraps around east-west), M switches the view, Space pauses or runs
//! the game, 1 to 5 set its speed, R and P open the research and production panels, and with `--play TAG` a left click selects your divisions in a province and a
//! right click sends them (Ctrl and right click declares war on the province's controller); Escape quits.
//! `--screenshot` and `--export` run without a person at the keyboard (see `view::USAGE`).
//!
//! The window draws the map with the GPU (`map_material`, `map.wgsl`); `--export` writes the CPU painters' images
//! (`render`), which show the map at one texel per map pixel and the far camera.

mod map_material;
mod panels;
mod play;
mod view;

use std::path::Path;
use std::process::ExitCode;

use bevy::camera::Projection;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::sprite_render::{Material2dPlugin, MeshMaterial2d};
use bevy::window::{PrimaryWindow, WindowResolution};
use map::Raster;
use render::borders::{BorderProfile, BorderStyle, SegmentGrid};
use render::overlay::{OverlayLayers, OverlayStyle};
use render::terrain::{TerrainInputs, TerrainStyle, TerrainTextures};

use crate::map_material::{MapMaterial, MapParams, Sampling};
use crate::view::{MapMode, Options, SCREENSHOT_AFTER_FRAMES};

/// Everything the game files give before anything is drawn.
struct Game {
    db: data::Database,
    vfs: vfs::Vfs,
    map: map::ProvinceMap,
    layout: render::PoliticalLayout,
    world: sim::World,
}

fn load_game() -> Result<Game, String> {
    let dir = std::env::var("HOI4_DIR").map_err(|_| "HOI4_DIR is not set (the game directory)".to_string())?;
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    if vfs.is_empty() {
        return Err(format!("no game files found in {dir}"));
    }
    eprintln!("loading definitions from {dir}");
    let (db, report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let errors = report.errors().count();
    eprintln!(
        "loaded: {errors} data problems, {} notes (keys deferred to later layers and the like)",
        report.issues.len() - errors
    );
    let world = sim::World::from_database(&db, &sim::Setup::default()).map_err(|e| e.to_string())?;
    let map = map::load_province_map(&vfs, &db.provinces).map_err(|e| e.to_string())?;
    let layout = render::PoliticalLayout::build(&db, &world);
    Ok(Game { db, vfs, map, layout, world })
}

fn report_untextured(report: &render::terrain::TerrainReport) {
    let untextured: u64 = report.untextured.values().sum();
    if untextured > 0 {
        let indices: Vec<&u8> = report.untextured.keys().collect();
        eprintln!("terrain: {untextured} land pixels without an atlas tile (terrain.bmp indices {indices:?})");
    }
}

/// The CPU image of `mode` (for `--export`).
fn paint_view(game: &Game, mode: MapMode) -> Result<Raster<[u8; 4]>, String> {
    if mode == MapMode::Political {
        return Ok(render::paint(&game.map, &game.layout, &game.db, &render::PoliticalStyle::default()));
    }
    let inputs = TerrainInputs::load(&game.vfs, &game.db, (game.map.width(), game.map.height()))
        .map_err(|e| format!("terrain: {e}"))?;
    let (terrain, report) = render::terrain::paint(&inputs, &TerrainStyle::default());
    report_untextured(&report);
    if mode == MapMode::Terrain {
        return Ok(terrain);
    }
    let style = OverlayStyle::from_defines(&game.db.defines).map_err(|e| e.to_string())?;
    render::overlay::paint(&game.map, &game.layout, &game.db, &terrain, &style).map_err(|e| e.to_string())
}

fn export(game: &Game, mode: MapMode, path: &Path) -> ExitCode {
    let written = paint_view(game, mode).and_then(|image| {
        std::fs::File::create(path)
            .map_err(|e| e.to_string())
            .and_then(|f| render::write_png(&image, std::io::BufWriter::new(f)).map_err(|e| e.to_string()))
    });
    match written {
        Ok(()) => {
            eprintln!("wrote {}", path.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {}: {e}", path.display());
            ExitCode::FAILURE
        }
    }
}

/// What the GPU map reads besides the political image.
struct TerrainLayers {
    tiles: Raster<u8>,
    heights: Raster<u8>,
    normals: Raster<[u8; 3]>,
    textures: TerrainTextures,
}

fn load_terrain_layers(game: &Game) -> Result<TerrainLayers, String> {
    let inputs =
        TerrainInputs::load(&game.vfs, &game.db, (game.map.width(), game.map.height())).map_err(|e| e.to_string())?;
    let textures = TerrainTextures::load(&game.vfs).map_err(|e| e.to_string())?;
    let untextured = inputs.tile_raster().as_slice().iter().filter(|&&t| t == render::terrain::NO_TILE).count();
    if untextured > 0 {
        eprintln!("terrain: {untextured} pixels without an atlas tile (drawn grey under the colour map)");
    }
    Ok(TerrainLayers { tiles: inputs.tile_raster(), heights: inputs.heights, normals: inputs.normals, textures })
}

/// What the GPU needs to draw the border lines.
struct BorderLayers {
    style: BorderStyle,
    profiles: Vec<BorderProfile>,
    /// Highlighted profiles at every pulse step (`render::borders::load_pulse_profiles`); empty when unavailable.
    pulse: Vec<BorderProfile>,
    grid: SegmentGrid,
    /// Sea crossings (`render::straits::gpu_data`) and their texture; `None` when the texture could not be read.
    straits: Option<(Vec<[f32; 4]>, Vec<dds::Image>)>,
}

fn load_border_layers(game: &Game) -> Result<BorderLayers, String> {
    let style = BorderStyle::from_defines(&game.db.defines).map_err(|e| e.to_string())?;
    let profiles = render::borders::load_profiles(&game.vfs, &style).map_err(|e| e.to_string())?;
    let pulse = render::borders::load_pulse_profiles(&game.vfs, &style).unwrap_or_else(|e| {
        eprintln!("warning: demilitarised pulse unavailable: {e}");
        Vec::new()
    });
    let rules = render::borders::BorderRules::from_database(&game.db);
    let lines = render::borders::lines(&game.map, &game.layout, &rules);
    let grid = SegmentGrid::build(&lines, (game.map.width(), game.map.height()));
    eprintln!("borders: {} lines, {} segments", lines.len(), grid.segments.len());
    let straits = match render::straits::load_texture(&game.vfs) {
        Ok(texture) => {
            let strait_style = render::straits::StraitStyle::default();
            let (placed, unplaced) = render::straits::straits(&game.map, &game.layout, &game.db, &strait_style);
            eprintln!("straits: {} crossings, {} not placed", placed.len(), unplaced.len());
            Some((render::straits::gpu_data(&placed), render::straits::styled_texture(&texture, &strait_style)))
        }
        Err(e) => {
            eprintln!("warning: sea crossings unavailable: {e}");
            None
        }
    };
    Ok(BorderLayers { style, profiles, pulse, grid, straits })
}

fn main() -> ExitCode {
    let options = match view::parse_args(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let game = match load_game() {
        Ok(g) => g,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(path) = &options.export {
        return export(&game, options.mode, path);
    }

    let political = render::paint(&game.map, &game.layout, &game.db, &render::PoliticalStyle::default());
    let terrain = match load_terrain_layers(&game) {
        Ok(t) => Some(t),
        Err(e) => {
            eprintln!("warning: terrain and overlay views unavailable: {e}");
            None
        }
    };
    let overlay = match OverlayStyle::from_defines(&game.db.defines) {
        Ok(style) => {
            let colours = render::overlay::owner_colours(&game.layout, &game.db);
            Some(render::overlay::layers(&game.map, &game.layout, &colours, &style))
        }
        Err(e) => {
            eprintln!("warning: overlay view unavailable: {e}");
            None
        }
    };
    let borders = match load_border_layers(&game) {
        Ok(b) => Some(b),
        Err(e) => {
            eprintln!("warning: border lines unavailable: {e}");
            None
        }
    };
    let mut available = Vec::new();
    if terrain.is_some() && overlay.is_some() {
        available.push(MapMode::Overlay);
    }
    if terrain.is_some() {
        available.push(MapMode::Terrain);
    }
    available.push(MapMode::Political);

    let size = (game.map.width(), game.map.height());
    let mut start_center = (0.0, 0.0);
    if let Some(id) = options.focus {
        match game.map.extents.get(&data::provinces::ProvinceId(id)) {
            Some(e) => {
                let b = e.bounds;
                let (cx, cy) = ((b.min_x + b.max_x) as f32 / 2.0, (b.min_y + b.max_y) as f32 / 2.0);
                start_center = view::pixel_to_world(cx, cy, size);
            }
            None => {
                eprintln!("error: province {id} is not on the map");
                return ExitCode::from(2);
            }
        }
    }
    let player = match options.play.as_deref().and_then(data::Tag::parse) {
        Some(tag) if game.world.owns_a_state(tag) => Some(tag),
        Some(tag) => {
            eprintln!("error: --play {tag}: no such country at the start");
            return ExitCode::from(2);
        }
        None => None,
    };
    let play = start_play(game, player);
    let shown = if available.contains(&options.mode) { options.mode } else { MapMode::Political };
    if shown != options.mode {
        eprintln!("warning: the {} view is unavailable; showing {}", options.mode.name(), shown.name());
    }
    let pending = PendingMap { political, terrain, overlay, borders };
    run_window(options, MapView { size, start_center }, MapState { shown, available, pending }, play)
}

/// Layers waiting to become textures at start-up.
struct PendingMap {
    political: Raster<[u8; 4]>,
    terrain: Option<TerrainLayers>,
    overlay: Option<OverlayLayers>,
    borders: Option<BorderLayers>,
}

#[derive(Resource)]
struct MapView {
    size: (u32, u32),
    /// World position to centre on at start (from `--focus`).
    start_center: (f32, f32),
}

#[derive(Resource)]
struct Settings(Options);

#[derive(Resource)]
struct MapState {
    shown: MapMode,
    available: Vec<MapMode>,
    pending: PendingMap,
}

#[derive(Resource)]
struct MapHandle(Handle<MapMaterial>);

/// Fade heights of the province and state lines, when lines are drawn.
#[derive(Resource)]
struct LineFade(BorderStyle);

/// One of the side-by-side copies of the map (`view::MAP_COPY_OFFSETS`).
#[derive(Component)]
struct MapCopy;

/// The simulation of the loaded game with the slice's systems, paused at the start.
fn start_play(game: Game, player: Option<data::Tag>) -> play::Play {
    let terrain = map::load_indexed_layer(&game.vfs, map::MapLayer::Terrain).ok();
    let (rules, report) = sim::Rules::from_game(&game.db, &game.map, terrain.as_ref());
    if report.combat.is_some() || report.movement.is_some() {
        eprintln!("warning: rules incomplete: {report:?}");
    }
    let mut simulation = sim::Simulation::with_rules(game.world, rules);
    for system in sim::slice_systems() {
        simulation.add_system(system);
    }
    play::Play::new(simulation, game.db, game.map, player)
}

fn run_window(options: Options, view: MapView, state: MapState, play: play::Play) -> ExitCode {
    let window = options.window.unwrap_or(view::DEFAULT_WINDOW);
    let open = match options.panel.as_deref() {
        Some("research") => Some(panels::Which::Research),
        Some("production") => Some(panels::Which::Production),
        _ => None,
    };
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "ClauseFree".into(),
            resolution: WindowResolution::new(window.0, window.1).with_scale_factor_override(1.0),
            // A fixed size keeps automatic screenshots comparable.
            resizable: options.screenshot.is_none(),
            ..default()
        }),
        ..default()
    }));
    bevy::asset::embedded_asset!(app, "map.wgsl");
    let exit = app
        .add_plugins(Material2dPlugin::<MapMaterial>::default())
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(view)
        .insert_resource(Settings(options))
        .insert_resource(state)
        .insert_resource(play)
        .insert_resource(panels::Panels::opened(open))
        .add_observer(panels::on_click)
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                zoom,
                pan,
                switch_mode,
                follow_camera_height,
                animate_pulse,
                panels::toggle,
                play::advance,
                play::orders,
                play::follow_control,
                play::draw_markers,
                play::draw_battles,
                play::show_status,
                panels::draw,
                quit_on_escape,
                auto_screenshot,
            )
                .chain(),
        )
        .run();
    match exit {
        AppExit::Success => ExitCode::SUCCESS,
        AppExit::Error(code) => ExitCode::from(code.get()),
    }
}

fn window_size(window: &Window) -> (f32, f32) {
    (window.physical_width() as f32, window.physical_height() as f32)
}

/// Rate at which the country colour fades into a country, for the current view.
fn fade_for(scale: f32, window_width: f32) -> f32 {
    render::overlay::camera_fade(view::camera_height(scale, window_width))
}

/// Opacity of the province and state lines for the current view.
fn line_opacity_for(style: &BorderStyle, scale: f32, window_width: f32) -> (f32, f32) {
    style.opacities(view::border_fade_height(scale, window_width))
}

#[allow(clippy::too_many_arguments)]
fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<bevy::render::storage::ShaderBuffer>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<MapMaterial>>,
    mut state: ResMut<MapState>,
    view: Res<MapView>,
    settings: Res<Settings>,
    window: Single<&Window, With<PrimaryWindow>>,
) {
    use map_material::{
        grid_buffers, mip_chain, placeholder, profile_texture, r8_raster, r8_uint_raster, rgb_raster, rgba_raster,
        strait_buffer,
    };
    let pending = std::mem::replace(
        &mut state.pending,
        PendingMap { political: Raster::from_fn(0, 0, |_, _| [0; 4]), terrain: None, overlay: None, borders: None },
    );
    let mut add = |image: Image| images.add(image);
    let political = add(rgba_raster(&pending.political, Sampling::map(false)));
    let (tiles, heights, normals, atlas, colormap, water_colormap, underwater) = match &pending.terrain {
        Some(t) => (
            add(r8_uint_raster(&t.tiles)),
            add(r8_raster(&t.heights, Sampling::map(true))),
            add(rgb_raster(&t.normals, Sampling::map(true))),
            // Tiles repeat inside the atlas by the shader's own arithmetic, so the atlas itself is clamped.
            add(mip_chain(&t.textures.atlas, Sampling { linear: true, repeat_x: false, repeat_y: false })),
            add(mip_chain(&t.textures.colormap, Sampling::map(true))),
            add(mip_chain(&t.textures.water_colormap, Sampling::map(true))),
            add(mip_chain(&t.textures.underwater, Sampling { linear: true, repeat_x: true, repeat_y: true })),
        ),
        None => (
            add(placeholder(TextureFormat::R8Uint)),
            add(placeholder(TextureFormat::R8Unorm)),
            add(placeholder(TextureFormat::Rgba8Unorm)),
            add(placeholder(TextureFormat::Rgba8Unorm)),
            add(placeholder(TextureFormat::Rgba8Unorm)),
            add(placeholder(TextureFormat::Rgba8Unorm)),
            add(placeholder(TextureFormat::Rgba8Unorm)),
        ),
    };
    let (owner, depth) = match &pending.overlay {
        Some(o) => (add(rgba_raster(&o.colour, Sampling::map(true))), add(r8_raster(&o.depth, Sampling::map(true)))),
        None => (add(placeholder(TextureFormat::Rgba8Unorm)), add(placeholder(TextureFormat::R8Unorm))),
    };
    let profiles = add(match &pending.borders {
        Some(b) => profile_texture(&b.profiles, &b.pulse),
        None => profile_texture(&[], &[]),
    });
    let [segments, cell_offsets, cell_entries] =
        grid_buffers(pending.borders.as_ref().map(|b| &b.grid)).map(|buffer| buffers.add(buffer));
    let strait_layers = pending.borders.as_ref().and_then(|b| b.straits.as_ref());
    let straits = buffers.add(strait_buffer(strait_layers.map_or(&[][..], |s| &s.0[..])));
    let strait_texture = match strait_layers {
        Some((_, levels)) => add(mip_chain(levels, Sampling { linear: true, repeat_x: true, repeat_y: true })),
        None => add(placeholder(TextureFormat::Rgba8Unorm)),
    };

    let win = window_size(&window);
    let scale = view::clamp_scale(settings.0.scale.unwrap_or(f32::INFINITY), view.size, win);
    let mut params = MapParams::new(view.size, &TerrainStyle::default(), state.shown, fade_for(scale, win.0));
    if let Some(b) = &pending.borders {
        params.set_borders(&b.style, &b.grid);
        let (province, state_lines) = line_opacity_for(&b.style, scale, win.0);
        params.set_line_opacity(province, state_lines);
        params.set_pulse(effects_clock_start(&settings.0));
        commands.insert_resource(LineFade(b.style));
        if let Some((data, _)) = &b.straits {
            params.set_straits(&render::straits::StraitStyle::default(), data.len() / 2);
        }
    }
    drop(pending);
    let material = materials.add(MapMaterial {
        params,
        tiles,
        heights,
        normals,
        atlas,
        colormap,
        water_colormap,
        underwater,
        owner,
        depth,
        political,
        segments,
        cell_offsets,
        cell_entries,
        profiles,
        straits,
        strait_texture,
    });
    let mesh = meshes.add(Rectangle::new(view.size.0 as f32, view.size.1 as f32));
    // The map wraps east-west: copies to the left and right fill the view past either edge.
    for offset in view::MAP_COPY_OFFSETS {
        commands.spawn((
            MapCopy,
            Mesh2d(mesh.clone()),
            MeshMaterial2d(material.clone()),
            Transform::from_xyz(offset * view.size.0 as f32, 0.0, 0.0),
        ));
    }
    commands.insert_resource(MapHandle(material));

    let (x, y) = view::clamp_center(view.start_center, scale, view.size, win);
    let mut ortho = OrthographicProjection::default_2d();
    ortho.scale = scale;
    commands.spawn((Camera2d, Projection::Orthographic(ortho), Transform::from_xyz(x, y, 0.0)));
}

fn zoom(
    scroll: Res<AccumulatedMouseScroll>,
    view: Res<MapView>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&mut Projection, &mut Transform), With<Camera2d>>,
) {
    if scroll.delta.y == 0.0 {
        return;
    }
    let (mut projection, mut transform) = camera.into_inner();
    let Projection::Orthographic(ortho) = projection.as_mut() else { return };
    let steps = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 100.0,
    };
    let win = window_size(&window);
    let old = ortho.scale;
    let new = view::clamp_scale(old * 0.85f32.powf(steps), view.size, win);
    // Keep the map point under the cursor in place.
    if let Some(cursor) = window.physical_cursor_position() {
        let offset = Vec2::new(cursor.x - win.0 / 2.0, win.1 / 2.0 - cursor.y);
        transform.translation += (offset * (old - new)).extend(0.0);
    }
    ortho.scale = new;
    let (x, y) = view::clamp_center((transform.translation.x, transform.translation.y), new, view.size, win);
    transform.translation = Vec3::new(x, y, transform.translation.z);
}

fn pan(
    motion: Res<AccumulatedMouseMotion>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    view: Res<MapView>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Projection, &mut Transform), With<Camera2d>>,
) {
    let (projection, mut transform) = camera.into_inner();
    let Projection::Orthographic(ortho) = projection else { return };
    let mut delta = Vec2::ZERO;
    if buttons.pressed(MouseButton::Left) || buttons.pressed(MouseButton::Middle) {
        delta += Vec2::new(-motion.delta.x, motion.delta.y) * ortho.scale;
    }
    let mut dir = Vec2::ZERO;
    for (keys_for, d) in [
        ([KeyCode::ArrowLeft, KeyCode::KeyA], Vec2::NEG_X),
        ([KeyCode::ArrowRight, KeyCode::KeyD], Vec2::X),
        ([KeyCode::ArrowUp, KeyCode::KeyW], Vec2::Y),
        ([KeyCode::ArrowDown, KeyCode::KeyS], Vec2::NEG_Y),
    ] {
        if keys.any_pressed(keys_for) {
            dir += d;
        }
    }
    // Half a window per second, whatever the zoom.
    let win = window_size(&window);
    delta += dir * win.0 * 0.5 * ortho.scale * time.delta_secs();
    if delta == Vec2::ZERO {
        return;
    }
    let (x, y) = view::clamp_center(
        (transform.translation.x + delta.x, transform.translation.y + delta.y),
        ortho.scale,
        view.size,
        win,
    );
    transform.translation = Vec3::new(x, y, transform.translation.z);
}

fn switch_mode(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<MapState>,
    handle: Option<Res<MapHandle>>,
    mut materials: ResMut<Assets<MapMaterial>>,
) {
    if !keys.just_pressed(KeyCode::KeyM) {
        return;
    }
    // The next view that can be drawn (some may be unavailable).
    let mut next = state.shown.next();
    while next != state.shown && !state.available.contains(&next) {
        next = next.next();
    }
    state.shown = next;
    if let Some(mut material) = handle.and_then(|h| materials.get_mut(&h.0)) {
        material.params.set_mode(next);
    }
}

/// Keeps the country colour's fade and the province and state lines' opacity in step with the zoom (only touching
/// the material when they change).
fn follow_camera_height(
    handle: Option<Res<MapHandle>>,
    line_fade: Option<Res<LineFade>>,
    mut materials: ResMut<Assets<MapMaterial>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<&Projection, With<Camera2d>>,
) {
    let Projection::Orthographic(ortho) = *camera else { return };
    let Some(handle) = handle else { return };
    let width = window_size(&window).0;
    let fade = fade_for(ortho.scale, width);
    let lines = line_fade.map(|f| line_opacity_for(&f.0, ortho.scale, width));
    let changed = materials.get(&handle.0).is_some_and(|m| {
        (m.params.view.y - fade).abs() > 1e-4
            || lines.is_some_and(|(p, s)| (m.params.lines.x - p).abs() > 1e-4 || (m.params.lines.y - s).abs() > 1e-4)
    });
    if changed && let Some(mut material) = materials.get_mut(&handle.0) {
        material.params.set_fade(fade);
        if let Some((province, state)) = lines {
            material.params.set_line_opacity(province, state);
        }
    }
}

/// Seconds on the effects' clock at start: `--time`, or 0.
fn effects_clock_start(options: &Options) -> f64 {
    options.time.unwrap_or(0.0)
}

/// Whether the effects' clock is held still: `--time` given, or a screenshot (repeatable shots).
fn effects_clock_held(options: &Options) -> bool {
    options.time.is_some() || options.screenshot.is_some()
}

/// Moves the demilitarised pulse with the clock (seconds since start, **guess**: the original's shader time is in
/// seconds), unless the clock is held.
fn animate_pulse(
    time: Res<Time>,
    settings: Res<Settings>,
    handle: Option<Res<MapHandle>>,
    line_fade: Option<Res<LineFade>>,
    mut materials: ResMut<Assets<MapMaterial>>,
) {
    if effects_clock_held(&settings.0) || line_fade.is_none() {
        return;
    }
    let Some(handle) = handle else { return };
    if let Some(mut material) = materials.get_mut(&handle.0) {
        material.params.set_pulse(effects_clock_start(&settings.0) + time.elapsed_secs_f64());
    }
}

fn quit_on_escape(keys: Res<ButtonInput<KeyCode>>, mut exit: MessageWriter<AppExit>) {
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
}

fn auto_screenshot(mut commands: Commands, settings: Res<Settings>, mut frames: Local<u32>) {
    let Some(path) = &settings.0.screenshot else { return };
    *frames += 1;
    if *frames != SCREENSHOT_AFTER_FRAMES {
        return;
    }
    let shown = path.display().to_string();
    commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path.clone())).observe(
        move |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
            eprintln!("screenshot written to {shown}");
            exit.write(AppExit::Success);
        },
    );
}
