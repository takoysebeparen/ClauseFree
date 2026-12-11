//! Research and production panels of the minimal interface (milestone M8): R opens research, P opens production.
//!
//! Our own layout (a column of text and buttons at the right edge), not the original's windows. Orders go to the
//! simulation as commands for the next game hour, so while the game is paused they wait.

use bevy::picking::events::PointerClick;
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use common::Fixed;
use sim::command::{Command, CommandKind, Issuer};
use sim::production::CountryProduction;

use crate::play::Play;

/// Panel width in screen pixels.
pub const PANEL_WIDTH: f32 = 380.0;

/// Technologies or equipment listed per page.
const PAGE: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Which {
    #[default]
    Research,
    Production,
}

/// Which panel is open and what is selected in it.
#[derive(Resource, Default)]
pub struct Panels {
    pub open: Option<Which>,
    /// The research slot new technologies go to.
    pub slot: usize,
    /// First item of the list shown.
    pub page: usize,
    /// The rows as last drawn.
    drawn: Vec<Row>,
    /// Factory changes ordered per line and not yet applied (orders run at the next game hour), and the hour they
    /// were counted at.
    pending: std::collections::BTreeMap<usize, i64>,
    pending_at: Option<sim::time::GameTime>,
}

/// What a button does.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub enum Action {
    SelectSlot(usize),
    Research(String),
    ClearSlot(usize),
    Page(isize),
    MoreFactories(usize),
    FewerFactories(usize),
    RemoveLine(usize),
    AddLine(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Row {
    Title(String),
    Text(String),
    Button(String, Action),
}

#[derive(Component)]
pub struct PanelRoot;

impl Panels {
    /// Panels with `open` shown at the start.
    pub fn opened(open: Option<Which>) -> Panels {
        Panels { open, ..Panels::default() }
    }
}

/// R and P open and close the panels.
pub fn toggle(keys: Res<ButtonInput<KeyCode>>, mut panels: ResMut<Panels>) {
    for (key, which) in [(KeyCode::KeyR, Which::Research), (KeyCode::KeyP, Which::Production)] {
        if keys.just_pressed(key) {
            panels.open = if panels.open == Some(which) { None } else { Some(which) };
            panels.page = 0;
        }
    }
}

/// Whether the cursor is over the open panel (the map ignores clicks there).
pub fn over_panel(panels: &Panels, window: &Window) -> bool {
    panels.open.is_some()
        && window.physical_cursor_position().is_some_and(|c| c.x > window.physical_width() as f32 - PANEL_WIDTH)
}

/// The localised name of `key`; `$other_key$` inside it is replaced by that key's text (one level).
fn name(play: &Play, key: &str) -> String {
    let loc = &play.db.localisation;
    let Some(text) = loc.get(key) else { return key.to_string() };
    let mut out = String::new();
    let mut parts = text.split('$');
    out.push_str(parts.next().unwrap_or(""));
    while let Some(inner) = parts.next() {
        let rest = parts.next();
        match (loc.get(inner), rest) {
            (Some(sub), Some(rest)) if !inner.is_empty() => {
                out.push_str(sub);
                out.push_str(rest);
            }
            _ => {
                out.push('$');
                out.push_str(inner);
                if let Some(rest) = rest {
                    out.push('$');
                    out.push_str(rest);
                }
            }
        }
    }
    out
}

fn research_rows(play: &Play, panels: &Panels) -> Vec<Row> {
    let Some(player) = play.player else { return vec![Row::Text("Start with --play TAG to give orders.".into())] };
    let world = play.sim.world();
    let Some(country) = world.research.get(&player) else { return vec![Row::Text("No research.".into())] };
    let Some(rules) = play.sim.rules().research.as_ref() else { return vec![Row::Text("No research rules.".into())] };
    let mut rows = vec![Row::Title(format!("Research ({} known)", country.known.len()))];
    for (i, slot) in country.slots.iter().enumerate() {
        let marker = if i == panels.slot { ">" } else { " " };
        let text = match &slot.tech {
            Some(t) => {
                let days = rules.techs.get(t).map(|info| {
                    let left = rules.points_needed(info) - country.progress.get(t).copied().unwrap_or(Fixed::ZERO);
                    let daily = rules.daily_points(info, Fixed::ZERO, world.time);
                    // At today's rate (the ahead-of-time penalty shrinks later), rounded up.
                    left.checked_div(daily).map_or(0, |d| d.trunc() + i64::from(d > Fixed::from_int(d.trunc())))
                });
                format!("{marker} Slot {}: {} (about {} days)", i + 1, name(play, t), days.unwrap_or(0))
            }
            None => format!("{marker} Slot {}: empty, {} days saved", i + 1, slot.saved.trunc()),
        };
        rows.push(Row::Button(text, Action::SelectSlot(i)));
        if slot.tech.is_some() {
            rows.push(Row::Button("    stop".into(), Action::ClearSlot(i)));
        }
    }
    let mut choosable: Vec<(i64, &String)> = rules
        .techs
        .iter()
        .filter(|(t, _)| country.can_start(rules, t).is_ok())
        .map(|(t, info)| (info.start_year.unwrap_or(i64::MIN), t))
        .collect();
    choosable.sort();
    rows.push(Row::Title(format!("Into slot {} ({} can be chosen):", panels.slot + 1, choosable.len())));
    for (year, tech) in choosable.iter().skip(panels.page).take(PAGE) {
        let year = if *year == i64::MIN { "    ".to_string() } else { year.to_string() };
        rows.push(Row::Button(format!("{year} {}", name(play, tech)), Action::Research((*tech).clone())));
    }
    page_rows(&mut rows, panels.page, choosable.len());
    rows
}

fn production_rows(play: &Play, panels: &Panels) -> Vec<Row> {
    let Some(player) = play.player else { return vec![Row::Text("Start with --play TAG to give orders.".into())] };
    let world = play.sim.world();
    let Some(rules) = play.sim.rules().production.as_ref() else {
        return vec![Row::Text("No production rules.".into())];
    };
    let factories = sim::production::available_factories(world).get(&player).copied().unwrap_or(0);
    let mut rows = vec![Row::Title(format!("Production ({factories} military factories)"))];
    let empty = CountryProduction::default();
    let country = world.production.get(&player).unwrap_or(&empty);
    for (i, line) in country.lines.iter().enumerate() {
        let used = usize::try_from(line.assigned).unwrap_or(0);
        let efficiency = if used == 0 {
            Fixed::ZERO
        } else {
            line.efficiency
                .iter()
                .take(used)
                .fold(Fixed::ZERO, |a, e| a + *e)
                .checked_div(Fixed::from_int(used as i64))
                .unwrap_or(Fixed::ZERO)
        };
        rows.push(Row::Text(format!(
            "{}: {}/{} factories, {}% efficiency, {} in stock",
            name(play, &line.equipment),
            line.assigned,
            line.factories,
            efficiency.trunc(),
            country.stockpile.get(&line.equipment).copied().unwrap_or(0)
        )));
        rows.push(Row::Button("    + factory".into(), Action::MoreFactories(i)));
        rows.push(Row::Button("    - factory".into(), Action::FewerFactories(i)));
        rows.push(Row::Button("    close line".into(), Action::RemoveLine(i)));
    }
    let known = world.research.get(&player);
    let is_known = |t: &str| known.is_some_and(|k| k.known.contains(t));
    let producible: Vec<&String> =
        rules.equipment.keys().filter(|e| CountryProduction::can_produce(rules, &is_known, e).is_ok()).collect();
    rows.push(Row::Title(format!("New line, 1 factory ({} kinds):", producible.len())));
    for e in producible.iter().skip(panels.page).take(PAGE) {
        rows.push(Row::Button(name(play, e), Action::AddLine((*e).clone())));
    }
    page_rows(&mut rows, panels.page, producible.len());
    rows
}

fn page_rows(rows: &mut Vec<Row>, page: usize, total: usize) {
    if page > 0 {
        rows.push(Row::Button("< previous".into(), Action::Page(-1)));
    }
    if page + PAGE < total {
        rows.push(Row::Button("next >".into(), Action::Page(1)));
    }
}

/// Rebuilds the open panel when what it shows changed.
pub fn draw(
    mut commands: Commands,
    play: Res<Play>,
    mut panels: ResMut<Panels>,
    roots: Query<Entity, With<PanelRoot>>,
) {
    let rows = match panels.open {
        None => Vec::new(),
        Some(Which::Research) => research_rows(&play, &panels),
        Some(Which::Production) => production_rows(&play, &panels),
    };
    if rows == panels.drawn && (panels.open.is_none() || !roots.is_empty()) {
        return;
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    panels.drawn = rows.clone();
    if panels.open.is_none() {
        return;
    }
    let font = |size: f32| TextFont { font_size: bevy::text::FontSize::Px(size), ..default() };
    commands
        .spawn((
            PanelRoot,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(0.0),
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                width: Val::Px(PANEL_WIDTH),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(2.0),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.92)),
        ))
        .with_children(|panel| {
            for row in rows {
                match row {
                    Row::Title(t) => {
                        panel.spawn((Text::new(t), font(16.0), TextColor(Color::srgb(1.0, 0.85, 0.5))));
                    }
                    Row::Text(t) => {
                        panel.spawn((Text::new(t), font(14.0), TextColor(Color::WHITE)));
                    }
                    Row::Button(t, action) => {
                        panel
                            .spawn((
                                action,
                                Node { padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)), ..default() },
                                BackgroundColor(Color::srgb(0.16, 0.18, 0.22)),
                            ))
                            .with_children(|b| {
                                b.spawn((Text::new(t), font(14.0), TextColor(Color::WHITE)));
                            });
                    }
                }
            }
        });
}

/// Turns a click on a button (an entity with an [`Action`], or text inside one) into a command or a panel change.
pub fn on_click(
    mut click: On<PointerClick>,
    actions: Query<&Action>,
    mut play: ResMut<Play>,
    mut panels: ResMut<Panels>,
) {
    if click.button != PointerButton::Primary {
        return;
    }
    let Ok(action) = actions.get(click.entity) else { return };
    click.propagate(false);
    let Some(country) = play.player else { return };
    let now = play.sim.world().time;
    if panels.pending_at != Some(now) {
        panels.pending.clear();
        panels.pending_at = Some(now);
    }
    {
        let line_factories = |play: &Play, line: usize| {
            play.sim.world().production.get(&country).and_then(|c| c.lines.get(line)).map_or(0, |l| l.factories)
        };
        let kind = match action.clone() {
            Action::SelectSlot(slot) => {
                panels.slot = slot;
                None
            }
            Action::Page(step) => {
                panels.page = if step < 0 { panels.page.saturating_sub(PAGE) } else { panels.page + PAGE };
                None
            }
            Action::Research(tech) => Some(CommandKind::Research { country, slot: panels.slot, tech: Some(tech) }),
            Action::ClearSlot(slot) => Some(CommandKind::Research { country, slot, tech: None }),
            Action::MoreFactories(line) | Action::FewerFactories(line) => {
                let step = if matches!(action, Action::MoreFactories(_)) { 1 } else { -1 };
                let pending = panels.pending.entry(line).or_insert(0);
                *pending += step;
                let factories = (line_factories(&play, line) + *pending).max(0);
                Some(CommandKind::SetLineFactories { country, line, factories })
            }
            Action::RemoveLine(line) => Some(CommandKind::RemoveProductionLine { country, line }),
            Action::AddLine(equipment) => Some(CommandKind::AddProductionLine { country, equipment, factories: 1 }),
        };
        if let Some(kind) = kind {
            let tick = play.sim.world().time.plus_hours(1);
            if let Err(e) = play.sim.submit(Command { tick, issuer: Issuer(0), kind }) {
                eprintln!("order not given: {e}");
            }
        }
    }
}
