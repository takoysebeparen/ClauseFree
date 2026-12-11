//! The simulation in the window (milestone M8, minimal interface, `docs/M8_SLICE.md`): the game clock runs with
//! pause and five speeds, divisions are drawn as markers, the player's divisions are selected with a left click
//! and sent with a right click, and the country colours follow province control.
//!
//! Everything here is our own interface, not a copy of the original's: the speeds (in game hours per second), the
//! markers (one square per country and province, in the country's colour, white when selected) and the controls.
//! When province control changes, the colours and the country border lines are repainted for the whole map.

use std::collections::BTreeMap;

use bevy::camera::Projection;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use data::Tag;
use data::provinces::ProvinceId;
use sim::Simulation;
use sim::army::DivisionId;
use sim::command::{Command, CommandKind, Issuer};

use crate::map_material::{MapMaterial, Sampling, grid_buffers, r8_raster, rgba_raster};
use crate::view;
use crate::{MapHandle, MapView};

/// Game hours per real second at speeds 1 to 5 (our choice; the original's speeds are not copied).
pub const HOURS_PER_SECOND: [f32; 5] = [1.0, 4.0, 12.0, 48.0, 168.0];

/// At most this many game hours are run in one frame, so the window stays responsive.
const MAX_HOURS_PER_FRAME: u32 = 24;

/// Marker size in screen pixels.
const MARKER_PIXELS: f32 = 9.0;

/// What the interface needs from the loaded game besides the simulation.
#[derive(Resource)]
pub struct Play {
    pub sim: Simulation,
    pub db: data::Database,
    pub map: map::ProvinceMap,
    /// The country the player commands.
    pub player: Option<Tag>,
    pub paused: bool,
    /// 1 to 5.
    pub speed: usize,
    /// Game hours due but not run yet.
    pub carry: f32,
    pub selected: Vec<DivisionId>,
    /// Province control when the map colours were last made.
    pub painted_control: BTreeMap<ProvinceId, Tag>,
    /// Markers as last drawn: (province, owner, selected).
    pub drawn: Vec<(ProvinceId, Tag, bool)>,
}

impl Play {
    pub fn new(sim: Simulation, db: data::Database, map: map::ProvinceMap, player: Option<Tag>) -> Play {
        let painted_control = sim.world().province_control.clone();
        Play {
            sim,
            db,
            map,
            player,
            paused: true,
            speed: 1,
            carry: 0.0,
            selected: Vec::new(),
            painted_control,
            drawn: Vec::new(),
        }
    }
}

/// A division marker: its place on the map and its position among the markers of one province.
#[derive(Component)]
pub struct Marker {
    base: Vec2,
    slot: f32,
    /// Share of the marker size: 1 for the dark frame, less for the coloured inside.
    part: f32,
}

/// Space pauses or runs, 1 to 5 set the speed; runs the hours due this frame.
pub fn advance(keys: Res<ButtonInput<KeyCode>>, time: Res<Time>, mut play: ResMut<Play>) {
    if keys.just_pressed(KeyCode::Space) {
        play.paused = !play.paused;
    }
    for (i, key) in
        [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5].into_iter().enumerate()
    {
        if keys.just_pressed(key) {
            play.speed = i + 1;
        }
    }
    if play.paused {
        play.carry = 0.0;
        return;
    }
    let rate = HOURS_PER_SECOND[play.speed.clamp(1, 5) - 1];
    play.carry += rate * time.delta_secs();
    let hours = (play.carry.floor() as u32).min(MAX_HOURS_PER_FRAME);
    play.carry = (play.carry - hours as f32).min(MAX_HOURS_PER_FRAME as f32);
    for _ in 0..hours {
        play.sim.step();
    }
}

/// The window title: date, speed, pause and the selection.
pub fn show_status(play: Res<Play>, mut window: Single<&mut Window, With<PrimaryWindow>>) {
    let world = play.sim.world();
    let date = world.time.to_date();
    let player = play.player.map_or("watching".to_string(), |t| t.to_string());
    let state = if play.paused { "paused" } else { "running" };
    let battles = world.battles.len();
    let ours = play.player.map_or(0, |p| {
        world
            .battles
            .values()
            .filter(|b| {
                b.attackers.iter().chain(&b.defenders).any(|d| world.divisions.get(d).is_some_and(|d| d.owner == p))
            })
            .count()
    });
    let title = format!(
        "ClauseFree - {:02}:00 {} {} {} - speed {} {state} - {player}, {} selected - {battles} battles ({ours} yours)",
        date.hour,
        date.day,
        month_name(date.month),
        date.year,
        play.speed,
        play.selected.len()
    );
    if window.title != title {
        window.title = title;
    }
}

fn month_name(month: u8) -> &'static str {
    const NAMES: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    NAMES.get(usize::from(month).saturating_sub(1)).copied().unwrap_or("?")
}

/// The province under the cursor, if any.
fn province_at_cursor(
    play: &Play,
    view_size: (u32, u32),
    window: &Window,
    camera: (&Projection, &Transform),
) -> Option<ProvinceId> {
    let Projection::Orthographic(ortho) = camera.0 else { return None };
    let cursor = window.physical_cursor_position()?;
    let win = (window.physical_width() as f32, window.physical_height() as f32);
    let wx = camera.1.translation.x + (cursor.x - win.0 / 2.0) * ortho.scale;
    let wy = camera.1.translation.y + (win.1 / 2.0 - cursor.y) * ortho.scale;
    let (px, py) = view::world_to_pixel(wx, wy, view_size)?;
    let id = *play.map.ids().get(px, py)?;
    (id != 0).then_some(ProvinceId(id))
}

/// Left click (without dragging) selects the player's divisions in a province; right click sends them there; Ctrl
/// and right click declares war on the province's controller.
#[allow(clippy::too_many_arguments)]
pub fn orders(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    panels: Res<crate::panels::Panels>,
    mut play: ResMut<Play>,
    view_size: Res<MapView>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Projection, &Transform), With<Camera2d>>,
    mut pressed_at: Local<Option<Vec2>>,
) {
    let Some(player) = play.player else { return };
    if crate::panels::over_panel(&panels, &window) {
        return;
    }
    let cursor = window.physical_cursor_position();
    if buttons.just_pressed(MouseButton::Left) {
        *pressed_at = cursor;
    }
    let clicked = buttons.just_released(MouseButton::Left)
        && matches!((*pressed_at, cursor), (Some(a), Some(b)) if a.distance(b) < 4.0);
    let (projection, transform) = camera.into_inner();
    if clicked {
        let province = province_at_cursor(&play, view_size.size, &window, (projection, transform));
        play.selected = province
            .map(|p| {
                play.sim
                    .world()
                    .divisions
                    .iter()
                    .filter(|(_, d)| d.owner == player && d.location == p)
                    .map(|(id, _)| *id)
                    .collect()
            })
            .unwrap_or_default();
    }
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    if buttons.just_pressed(MouseButton::Right) && ctrl {
        let Some(target) = province_at_cursor(&play, view_size.size, &window, (projection, transform)) else { return };
        let Some(defender) = play.sim.world().province_control.get(&target).copied() else { return };
        if defender != player && !play.sim.world().at_war(player, defender) {
            let tick = play.sim.world().time.plus_hours(1);
            let kind = CommandKind::DeclareWar { attacker: player, defender };
            match play.sim.submit(Command { tick, issuer: Issuer(0), kind }) {
                Ok(_) => eprintln!("{player} declares war on {defender}"),
                Err(e) => eprintln!("war not declared: {e}"),
            }
        }
        return;
    }
    if buttons.just_pressed(MouseButton::Right) && !play.selected.is_empty() {
        let Some(target) = province_at_cursor(&play, view_size.size, &window, (projection, transform)) else { return };
        let tick = play.sim.world().time.plus_hours(1);
        let selected = play.selected.clone();
        for division in selected {
            let command = Command { tick, issuer: Issuer(0), kind: CommandKind::Move { division, target } };
            if let Err(e) = play.sim.submit(command) {
                eprintln!("order not given: {e}");
            }
        }
    }
}

/// Redraws the division markers when divisions moved or the selection changed, and keeps them a fixed size on
/// screen.
pub fn draw_markers(
    mut commands: Commands,
    mut play: ResMut<Play>,
    view_size: Res<MapView>,
    markers: Query<Entity, With<Marker>>,
    mut sprites: Query<(&Marker, &mut Transform), Without<Camera2d>>,
    camera: Single<&Projection, With<Camera2d>>,
) {
    let Projection::Orthographic(ortho) = *camera else { return };
    let size = MARKER_PIXELS * ortho.scale;
    let mut groups: BTreeMap<(ProvinceId, Tag), bool> = BTreeMap::new();
    for (id, d) in &play.sim.world().divisions {
        *groups.entry((d.location, d.owner)).or_insert(false) |= play.selected.contains(id);
    }
    let now: Vec<(ProvinceId, Tag, bool)> = groups.into_iter().map(|((p, t), s)| (p, t, s)).collect();
    if now != play.drawn {
        for e in &markers {
            commands.entity(e).despawn();
        }
        let rules = play.sim.rules();
        let mut previous: Option<ProvinceId> = None;
        let mut slot = 0.0;
        for (province, owner, selected) in &now {
            slot = if previous == Some(*province) { slot + 1.0 } else { 0.0 };
            previous = Some(*province);
            let Some(node) = rules.network.nodes.get(province) else { continue };
            let (x, y) = view::pixel_to_world(node.centre.0 as f32, node.centre.1 as f32, view_size.size);
            let colour = if *selected {
                Color::WHITE
            } else {
                let c =
                    play.db.countries.get(*owner).and_then(render::colors::political_color).unwrap_or([200, 200, 200]);
                Color::srgb_u8(c[0], c[1], c[2])
            };
            // Markers of several countries in one province sit side by side.
            let base = Vec2::new(x, y);
            for (part, colour) in [(1.0, Color::BLACK), (0.7, colour)] {
                commands.spawn((
                    Marker { base, slot, part },
                    Sprite::from_color(colour, Vec2::ONE),
                    place(base, slot, size, part),
                ));
            }
        }
        play.drawn = now;
    } else {
        for (marker, mut t) in &mut sprites {
            *t = place(marker.base, marker.slot, size, marker.part);
        }
    }
}

fn place(base: Vec2, slot: f32, size: f32, part: f32) -> Transform {
    let z = 1.0 + (1.0 - part);
    Transform::from_xyz(base.x + slot * size * 1.3, base.y, z).with_scale(Vec3::new(size * part, size * part, 1.0))
}

/// Repaints the country colours when province control changed.
pub fn follow_control(
    mut play: ResMut<Play>,
    handle: Option<Res<MapHandle>>,
    mut materials: ResMut<Assets<MapMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<bevy::render::storage::ShaderBuffer>>,
) {
    if play.sim.world().province_control == play.painted_control {
        return;
    }
    play.painted_control = play.sim.world().province_control.clone();
    let Some(handle) = handle else { return };
    let Some(material) = materials.get(&handle.0) else { return };
    let (political_image, owner_image, depth_image) =
        (material.political.clone(), material.owner.clone(), material.depth.clone());
    let buffer_handles = [material.segments.clone(), material.cell_offsets.clone(), material.cell_entries.clone()];
    // Lines are drawn only when they could be loaded at the start (`MapParams::set_borders`).
    let has_lines = material.params.lines.z > 0.5;
    let started = std::time::Instant::now();
    let layout = render::PoliticalLayout::build(&play.db, play.sim.world());
    let political = render::paint(&play.map, &layout, &play.db, &render::PoliticalStyle::default());
    if let Some(mut image) = images.get_mut(&political_image) {
        *image = rgba_raster(&political, Sampling::map(false));
    }
    if let Ok(style) = render::overlay::OverlayStyle::from_defines(&play.db.defines) {
        let colours = render::overlay::owner_colours(&layout, &play.db);
        let layers = render::overlay::layers(&play.map, &layout, &colours, &style);
        if let Some(mut image) = images.get_mut(&owner_image) {
            *image = rgba_raster(&layers.colour, Sampling::map(true));
        }
        if let Some(mut image) = images.get_mut(&depth_image) {
            *image = r8_raster(&layers.depth, Sampling::map(true));
        }
    }
    // The border lines between countries follow the new controllers too.
    let mut grid = None;
    if has_lines && let Ok(style) = render::borders::BorderStyle::from_defines(&play.db.defines) {
        let rules = render::borders::BorderRules::from_database(&play.db);
        let lines = render::borders::lines(&play.map, &layout, &rules);
        let g = render::borders::SegmentGrid::build(&lines, (play.map.width(), play.map.height()));
        for (handle, buffer) in buffer_handles.iter().zip(grid_buffers(Some(&g))) {
            if let Some(mut b) = buffers.get_mut(handle) {
                *b = buffer;
            }
        }
        grid = Some((style, g));
    }
    eprintln!("map repainted for new province control in {:.2} s", started.elapsed().as_secs_f32());
    // Touch the material so that its bind group is rebuilt with the new images and buffers.
    if let Some(mut material) = materials.get_mut(&handle.0)
        && let Some((style, g)) = &grid
    {
        material.params.set_borders(style, g);
    } else {
        let _ = materials.get_mut(&handle.0);
    }
}

/// A battle marker: a red square under the division markers of a province where a battle is fought.
#[derive(Component)]
pub struct BattleMarker {
    base: Vec2,
}

/// Draws the battles (provinces being attacked) and keeps their markers a fixed size on screen.
pub fn draw_battles(
    mut commands: Commands,
    play: Res<Play>,
    view_size: Res<MapView>,
    markers: Query<Entity, With<BattleMarker>>,
    mut sprites: Query<(&BattleMarker, &mut Transform), Without<Camera2d>>,
    camera: Single<&Projection, With<Camera2d>>,
    mut drawn: Local<Vec<ProvinceId>>,
) {
    let Projection::Orthographic(ortho) = *camera else { return };
    let size = MARKER_PIXELS * 2.2 * ortho.scale;
    let now: Vec<ProvinceId> = play.sim.world().battles.keys().copied().collect();
    if now != *drawn {
        for e in &markers {
            commands.entity(e).despawn();
        }
        for province in &now {
            let Some(node) = play.sim.rules().network.nodes.get(province) else { continue };
            let (x, y) = view::pixel_to_world(node.centre.0 as f32, node.centre.1 as f32, view_size.size);
            let base = Vec2::new(x, y);
            commands.spawn((
                BattleMarker { base },
                Sprite::from_color(Color::srgb(0.85, 0.1, 0.1), Vec2::ONE),
                Transform::from_xyz(base.x, base.y, 0.5).with_scale(Vec3::new(size, size, 1.0)),
            ));
        }
        *drawn = now;
    } else {
        for (marker, mut t) in &mut sprites {
            *t = Transform::from_xyz(marker.base.x, marker.base.y, 0.5).with_scale(Vec3::new(size, size, 1.0));
        }
    }
}
