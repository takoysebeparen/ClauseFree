//! ClauseFree window: the map at the start date, as country colours over the terrain (as the original shows it), as
//! bare terrain or as the flat political map (`docs/M6_MAP.md`, steps 2 and 5).
//!
//! A developer build, not the game interface. Controls: mouse wheel zooms at the cursor, left or middle mouse button
//! drags the map, arrow keys / WASD pan (the map wraps around east-west), M switches the view, Escape quits. `--screenshot` and `--export` run without a person at the
//! keyboard (see `view::USAGE`).

mod view;

use std::path::Path;
use std::process::ExitCode;

use bevy::asset::RenderAssetUsages;
use bevy::camera::Projection;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::window::{PrimaryWindow, WindowResolution};
use map::Raster;

use crate::view::{MapMode, Options, SCREENSHOT_AFTER_FRAMES};

/// Everything loaded before the window opens.
struct Loaded {
    /// The painted views. The political view is always there; the terrain and overlay views are missing if the
    /// terrain files or the defines could not be read (the reason was printed).
    views: Vec<(MapMode, Raster<[u8; 4]>)>,
    map: map::ProvinceMap,
}

fn load() -> Result<Loaded, String> {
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
    let political = render::paint(&map, &layout, &db, &render::PoliticalStyle::default());
    let mut views = Vec::new();
    let terrain = match render::terrain::TerrainInputs::load(&vfs, &db, (map.width(), map.height())) {
        Ok(inputs) => {
            let (image, report) = render::terrain::paint(&inputs, &render::terrain::TerrainStyle::default());
            let untextured: u64 = report.untextured.values().sum();
            if untextured > 0 {
                let indices: Vec<&u8> = report.untextured.keys().collect();
                eprintln!("terrain: {untextured} land pixels without an atlas tile (terrain.bmp indices {indices:?})");
            }
            Some(image)
        }
        Err(e) => {
            eprintln!("warning: terrain view unavailable: {e}");
            None
        }
    };
    if let Some(terrain) = terrain {
        let overlay = render::overlay::OverlayStyle::from_defines(&db.defines)
            .and_then(|style| render::overlay::paint(&map, &layout, &db, &terrain, &style));
        match overlay {
            Ok(image) => views.push((MapMode::Overlay, image)),
            Err(e) => eprintln!("warning: overlay view unavailable: {e}"),
        }
        views.push((MapMode::Terrain, terrain));
    }
    views.push((MapMode::Political, political));
    Ok(Loaded { views, map })
}

fn main() -> ExitCode {
    let options = match view::parse_args(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let loaded = match load() {
        Ok(l) => l,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(path) = &options.export {
        let Some((_, image)) = loaded.views.iter().find(|(m, _)| *m == options.mode) else {
            eprintln!("error: the {} view is unavailable", options.mode.name());
            return ExitCode::FAILURE;
        };
        let written = std::fs::File::create(path)
            .map_err(|e| e.to_string())
            .and_then(|f| render::write_png(image, std::io::BufWriter::new(f)).map_err(|e| e.to_string()));
        return match written {
            Ok(()) => {
                eprintln!("wrote {}", path.display());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {}: {e}", path.display());
                ExitCode::FAILURE
            }
        };
    }
    run_window(options, loaded)
}

#[derive(Resource)]
struct MapView {
    size: (u32, u32),
    options: Options,
    /// World position to centre on at start (from `--focus`).
    start_center: (f32, f32),
}

/// One of the side-by-side copies of the map sprite (`view::MAP_COPY_OFFSETS`).
#[derive(Component)]
struct MapCopy;

/// The painted views: images until the first frame, then handles.
#[derive(Resource)]
struct MapTextures {
    pending: Vec<(MapMode, Image)>,
    handles: Vec<(MapMode, Handle<Image>)>,
    shown: MapMode,
}

fn gpu_image(raster: &Raster<[u8; 4]>) -> Image {
    let bytes: Vec<u8> = raster.as_slice().iter().flatten().copied().collect();
    Image::new(
        Extent3d { width: raster.width(), height: raster.height(), depth_or_array_layers: 1 },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn run_window(options: Options, loaded: Loaded) -> ExitCode {
    let size = (loaded.map.width(), loaded.map.height());
    let mut start_center = (0.0, 0.0);
    if let Some(id) = options.focus {
        match loaded.map.extents.get(&data::provinces::ProvinceId(id)) {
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
    let pending: Vec<(MapMode, Image)> = loaded.views.iter().map(|(m, r)| (*m, gpu_image(r))).collect();
    let shown = if pending.iter().any(|(m, _)| *m == options.mode) { options.mode } else { MapMode::Political };
    if shown != options.mode {
        eprintln!("warning: the {} view is unavailable; showing {}", options.mode.name(), shown.name());
    }
    drop(loaded);
    let window = options.window.unwrap_or(view::DEFAULT_WINDOW);

    let exit = App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "ClauseFree".into(),
                        resolution: WindowResolution::new(window.0, window.1).with_scale_factor_override(1.0),
                        // A fixed size keeps automatic screenshots comparable.
                        resizable: options.screenshot.is_none(),
                        ..default()
                    }),
                    ..default()
                })
                // Map pixels stay sharp when magnified.
                .set(ImagePlugin::default_nearest()),
        )
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(MapView { size, options, start_center })
        .insert_resource(MapTextures { pending, handles: Vec::new(), shown })
        .add_systems(Startup, setup)
        .add_systems(Update, (zoom, pan, switch_mode, quit_on_escape, auto_screenshot))
        .run();
    match exit {
        AppExit::Success => ExitCode::SUCCESS,
        AppExit::Error(code) => ExitCode::from(code.get()),
    }
}

fn window_size(window: &Window) -> (f32, f32) {
    (window.physical_width() as f32, window.physical_height() as f32)
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut textures: ResMut<MapTextures>,
    view: Res<MapView>,
    window: Single<&Window, With<PrimaryWindow>>,
) {
    let pending = std::mem::take(&mut textures.pending);
    textures.handles = pending.into_iter().map(|(mode, image)| (mode, images.add(image))).collect();
    let shown = textures.shown;
    if let Some((_, handle)) = textures.handles.iter().find(|(m, _)| *m == shown) {
        // The map wraps east-west: copies to the left and right fill the view past either edge.
        for offset in view::MAP_COPY_OFFSETS {
            commands.spawn((
                MapCopy,
                Sprite::from_image(handle.clone()),
                Transform::from_xyz(offset * view.size.0 as f32, 0.0, 0.0),
            ));
        }
    }
    let win = window_size(&window);
    let scale = view::clamp_scale(view.options.scale.unwrap_or(f32::INFINITY), view.size, win);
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
    mut textures: ResMut<MapTextures>,
    mut sprites: Query<&mut Sprite, With<MapCopy>>,
) {
    if !keys.just_pressed(KeyCode::KeyM) {
        return;
    }
    // The next view that was painted (some may be unavailable).
    let mut next = textures.shown.next();
    while next != textures.shown && !textures.handles.iter().any(|(m, _)| *m == next) {
        next = next.next();
    }
    if let Some((_, handle)) = textures.handles.iter().find(|(m, _)| *m == next) {
        for mut sprite in &mut sprites {
            sprite.image = handle.clone();
        }
        textures.shown = next;
    }
}

fn quit_on_escape(keys: Res<ButtonInput<KeyCode>>, mut exit: MessageWriter<AppExit>) {
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
}

fn auto_screenshot(mut commands: Commands, view: Res<MapView>, mut frames: Local<u32>) {
    let Some(path) = &view.options.screenshot else { return };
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
