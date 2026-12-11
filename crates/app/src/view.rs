//! Camera arithmetic and command-line options, kept free of Bevy so that they can be tested headless.

use std::path::PathBuf;

/// Size of the window when none is given.
pub const DEFAULT_WINDOW: (u32, u32) = (1600, 900);
/// Closest zoom: one map pixel covers this many screen pixels.
pub const MAX_MAGNIFICATION: f32 = 16.0;
/// Frames rendered before an automatic screenshot, so that the map textures are on the GPU and the map shader is
/// compiled (Bevy compiles pipelines in the background; until then the map is not drawn).
pub const SCREENSHOT_AFTER_FRAMES: u32 = 120;

/// Which painted view is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapMode {
    /// Owners' colours over the terrain, as the original's political map (`render::overlay`).
    #[default]
    Overlay,
    /// Terrain, colour map, relief and water without country colours (`render::terrain`).
    Terrain,
    /// Flat owners' colours and borders (`render::political`).
    Political,
}

impl MapMode {
    /// The view M switches to.
    pub fn next(self) -> MapMode {
        match self {
            MapMode::Overlay => MapMode::Terrain,
            MapMode::Terrain => MapMode::Political,
            MapMode::Political => MapMode::Overlay,
        }
    }

    /// The name used on the command line.
    pub fn name(self) -> &'static str {
        match self {
            MapMode::Overlay => "overlay",
            MapMode::Terrain => "terrain",
            MapMode::Political => "political",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Options {
    /// The view shown first (and the one `--export` writes).
    pub mode: MapMode,
    /// Write the painted view of `mode` (full size) to this PNG and exit, without opening a window.
    pub export: Option<PathBuf>,
    /// Open the window, take a screenshot into this PNG after a few frames and exit.
    pub screenshot: Option<PathBuf>,
    /// Window size in physical pixels.
    pub window: Option<(u32, u32)>,
    /// Centre the camera on this province.
    pub focus: Option<u32>,
    /// Map pixels per screen pixel (1 = one to one, 0.25 = four times magnified). Default: the whole map fits.
    pub scale: Option<f32>,
    /// Seconds on the clock of the animated map effects (the demilitarised pulse), held still. Default: the clock
    /// runs, except for `--screenshot`, which holds it at 0 so that shots are repeatable.
    pub time: Option<f64>,
    /// The country the player commands (its tag). Without it the window only watches the simulation run.
    pub play: Option<String>,
    /// A panel open at the start: `research` or `production`.
    pub panel: Option<String>,
}

pub const USAGE: &str = "usage: clausefree [--mode overlay|terrain|political] [--export map.png] \
[--screenshot shot.png] [--window 1600x900] [--focus <province id>] [--scale <map pixels per screen pixel>] \
[--time <seconds>] [--play <TAG>] [--panel research|production]\n\
In the window, M switches between the views: overlay (country colours over the terrain), terrain, political.\n\
Space pauses or runs the game, 1 to 5 set its speed; with --play, a left click on a province selects your \
divisions there, a right click sends them to the province under the cursor and Ctrl with a right click \
declares war on its controller.\n\
The game directory is taken from the HOI4_DIR environment variable.";

/// Parses the command line (without the program name).
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let mut o = Options::default();
    let mut it = args.into_iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--mode" => {
                let v = value()?;
                o.mode = [MapMode::Overlay, MapMode::Terrain, MapMode::Political]
                    .into_iter()
                    .find(|m| m.name() == v)
                    .ok_or_else(|| format!("--mode {v}: expected overlay, terrain or political"))?;
            }
            "--export" => o.export = Some(PathBuf::from(value()?)),
            "--screenshot" => o.screenshot = Some(PathBuf::from(value()?)),
            "--window" => {
                let v = value()?;
                let parsed = v
                    .split_once(['x', 'X'])
                    .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
                    .filter(|(w, h)| *w > 0 && *h > 0);
                o.window = Some(parsed.ok_or_else(|| format!("--window {v}: expected WIDTHxHEIGHT"))?);
            }
            "--focus" => {
                let v = value()?;
                o.focus = Some(v.parse().map_err(|_| format!("--focus {v}: expected a province id"))?);
            }
            "--scale" => {
                let v = value()?;
                let s: f32 = v.parse().map_err(|_| format!("--scale {v}: expected a number"))?;
                if !(s.is_finite() && s > 0.0) {
                    return Err(format!("--scale {v}: must be a positive number"));
                }
                o.scale = Some(s);
            }
            "--time" => {
                let v = value()?;
                let t: f64 = v.parse().map_err(|_| format!("--time {v}: expected a number of seconds"))?;
                if !t.is_finite() {
                    return Err(format!("--time {v}: must be a finite number"));
                }
                o.time = Some(t);
            }
            "--play" => {
                let v = value()?;
                if data::Tag::parse(&v).is_none() {
                    return Err(format!("--play {v}: expected a country tag"));
                }
                o.play = Some(v);
            }
            "--panel" => {
                let v = value()?;
                if v != "research" && v != "production" {
                    return Err(format!("--panel {v}: expected research or production"));
                }
                o.panel = Some(v);
            }
            "-h" | "--help" => return Err(USAGE.to_string()),
            other => return Err(format!("unknown argument {other}\n{USAGE}")),
        }
    }
    Ok(o)
}

/// Furthest zoom (map pixels per screen pixel): the map width fills the window, as in the original fully zoomed out
/// (oracle M1, `docs/CANON.md`, "Map camera, wrap-around and map modes"). The view is then never wider than the
/// map, so the three copies of the map drawn side by side ([`MAP_COPY_OFFSETS`]) always cover it.
pub fn fit_scale(map: (u32, u32), window: (f32, f32)) -> f32 {
    (map.0 as f32 / window.0.max(1.0)).max(1.0 / MAX_MAGNIFICATION)
}

/// Keeps the scale between the closest zoom and the furthest ([`fit_scale`]).
pub fn clamp_scale(scale: f32, map: (u32, u32), window: (f32, f32)) -> f32 {
    let lo = 1.0 / MAX_MAGNIFICATION;
    let hi = fit_scale(map, window).max(lo);
    if scale.is_finite() { scale.clamp(lo, hi) } else { hi }
}

/// Horizontal positions, in map widths, of the copies of the map drawn side by side for the east-west wrap.
pub const MAP_COPY_OFFSETS: [f32; 3] = [-1.0, 0.0, 1.0];

/// Brings a horizontal world position into the map's own span `[-width / 2, width / 2]`, moving it by whole map
/// widths (the map wraps east-west; oracle M1).
pub fn wrap_x(x: f32, map_width: u32) -> f32 {
    let w = map_width as f32;
    if !(x.is_finite() && w > 0.0) {
        return 0.0;
    }
    (x + w / 2.0).rem_euclid(w) - w / 2.0
}

/// Normalises the camera centre (world units, origin at the map centre, y up). East-west the map wraps around, so
/// the centre is only brought back into the map's span ([`wrap_x`]); north-south the view is kept on the map, and if
/// it is taller than the map the map is centred.
pub fn clamp_center(center: (f32, f32), scale: f32, map: (u32, u32), window: (f32, f32)) -> (f32, f32) {
    let half_map = map.1 as f32 / 2.0;
    let half_view = window.1 * scale / 2.0;
    let y = if half_view >= half_map || !center.1.is_finite() {
        0.0
    } else {
        center.1.clamp(-half_map + half_view, half_map - half_view)
    };
    (wrap_x(center.0, map.0), y)
}

/// Height of the original's map camera (world units = map pixels) per map pixel of view width.
///
/// **Calibrated guess** (`docs/CANON.md`, "Country colours over the terrain"): no file gives the original's camera
/// height for a view. The shaders fade the country colour by camera height (`render::overlay::camera_fade`), and
/// oracle M1 shows a well-filled interior at `europe_x8` (about 200 map pixels across) and none at `europe_max`
/// (about 100). Compared by eye at 1.0, 1.33 and 1.7: 1.7 matches both shots; below it `europe_x8` keeps only a
/// thin band. The first guess (the whole map width at `NFrontend.CAMERA_MAX_HEIGHT` = 3000, i.e. 0.53) was clearly
/// too low. To be replaced by a measurement of the original's camera.
pub const CAMERA_HEIGHT_PER_VIEW_PIXEL: f32 = 1.7;

/// Height of the original's camera that would show as much map width as our view does
/// ([`CAMERA_HEIGHT_PER_VIEW_PIXEL`]).
pub fn camera_height(scale: f32, window_width: f32) -> f32 {
    scale * window_width * CAMERA_HEIGHT_PER_VIEW_PIXEL
}

/// Value compared with the province and state line fade heights (`NGraphics.PROVINCE_BORDER_FADE_NEAR/FAR` = 200 /
/// 300, `STATE_BORDER_FADE_NEAR/FAR` = 400 / 500) per map pixel of view width.
///
/// **Calibrated guess** (`docs/CANON.md`, "Border lines"): the files do not say what those heights are measured
/// in. They cannot be the camera height of [`CAMERA_HEIGHT_PER_VIEW_PIXEL`]: oracle M1 shows province lines at full
/// strength at `europe_x8` (200 map pixels across, camera height 340 there, past the province "far" of 300). The
/// shots bound the factor: province and state lines at full strength at `europe_x8` (≤ 200 / 200 = 1.0), none on
/// land at `europe_x2` (800 across; state "far" 500 / 800 = 0.625 or more). 0.8 lies between; nothing narrower is
/// measured. To be replaced by a measurement of the original's camera.
pub const BORDER_FADE_HEIGHT_PER_VIEW_PIXEL: f32 = 0.8;

/// The value the line fade heights are compared with, for a view ([`BORDER_FADE_HEIGHT_PER_VIEW_PIXEL`]).
pub fn border_fade_height(scale: f32, window_width: f32) -> f32 {
    scale * window_width * BORDER_FADE_HEIGHT_PER_VIEW_PIXEL
}

/// World position (origin at the map centre, y up) of the centre of map pixel `(x, y)` (origin top-left, y down).
pub fn pixel_to_world(x: f32, y: f32, map: (u32, u32)) -> (f32, f32) {
    (x + 0.5 - map.0 as f32 / 2.0, map.1 as f32 / 2.0 - (y + 0.5))
}

/// The map pixel under world position `(x, y)` (the inverse of [`pixel_to_world`], wrapping east-west), or `None`
/// north or south of the map.
pub fn world_to_pixel(x: f32, y: f32, map: (u32, u32)) -> Option<(u32, u32)> {
    let px = (wrap_x(x, map.0) + map.0 as f32 / 2.0).floor();
    let py = (map.1 as f32 / 2.0 - y).floor();
    (py >= 0.0 && py < map.1 as f32).then(|| ((px as u32).min(map.0.saturating_sub(1)), py as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn parses_all_options() {
        let o = parse_args(args(
            "--export a.png --screenshot b.png --window 800x600 --focus 42 --scale 0.5 --time 1.25 --play GER",
        ))
        .expect("valid");
        assert_eq!(o.play.as_deref(), Some("GER"));
        assert_eq!(o.time, Some(1.25));
        assert_eq!(o.export, Some(PathBuf::from("a.png")));
        assert_eq!(o.screenshot, Some(PathBuf::from("b.png")));
        assert_eq!((o.window, o.focus, o.scale), (Some((800, 600)), Some(42), Some(0.5)));
        assert_eq!(o.mode, MapMode::Overlay, "overlay unless asked");
        for m in [MapMode::Overlay, MapMode::Terrain, MapMode::Political] {
            assert_eq!(parse_args(args(&format!("--mode {}", m.name()))).map(|o| o.mode), Ok(m));
            assert_eq!(m.next().next().next(), m, "M cycles through all three");
            assert_ne!(m.next(), m);
        }
        assert_eq!(parse_args(Vec::new()), Ok(Options::default()));
    }

    #[test]
    fn world_positions_land_on_their_pixels() {
        let map = (5632, 2048);
        for (x, y) in [(0, 0), (5631, 2047), (100, 17), (2816, 1024)] {
            let (wx, wy) = pixel_to_world(x as f32, y as f32, map);
            assert_eq!(world_to_pixel(wx, wy, map), Some((x, y)));
            // One map width to the east is the same pixel.
            assert_eq!(world_to_pixel(wx + 5632.0, wy, map), Some((x, y)));
        }
        assert_eq!(world_to_pixel(0.0, 1025.0, map), None, "north of the map");
    }

    #[test]
    fn rejects_bad_options() {
        for bad in [
            "--mode relief",
            "--window 800",
            "--window 0x5",
            "--focus x",
            "--scale -1",
            "--scale nan",
            "--time inf",
            "--time soon",
            "--export",
            "--play",
            "--play germany",
            "--panel trade",
            "--what",
        ] {
            assert!(parse_args(args(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn camera_limits() {
        let map = (5632, 2048);
        let win = (1600.0, 900.0);
        assert_eq!(fit_scale(map, win), 5632.0 / 1600.0);
        assert_eq!(clamp_scale(100.0, map, win), 5632.0 / 1600.0);
        assert_eq!(clamp_scale(0.001, map, win), 1.0 / MAX_MAGNIFICATION);
        assert_eq!(clamp_scale(f32::NAN, map, win), 5632.0 / 1600.0);
        // Fully out, the map width fills the window whatever its shape; the view is never wider than the map.
        assert_eq!(fit_scale(map, (1000.0, 2000.0)), 5.632);
        assert_eq!(fit_scale(map, (5632.0, 500.0)), 1.0);
        assert_eq!(fit_scale(map, (1_000_000.0, 10.0)), 1.0 / MAX_MAGNIFICATION);
        // At scale 1 the view is 1600 × 900: y stays within ±(1024 − 450); x wraps by whole map widths.
        assert_eq!(clamp_center((10_000.0, -10_000.0), 1.0, map, win), (10_000.0 - 2.0 * 5632.0, -574.0));
        assert_eq!(clamp_center((5.0, 5.0), 1.0, map, win), (5.0, 5.0));
        assert_eq!(clamp_center((2816.0 + 10.0, 0.0), 1.0, map, win), (-2816.0 + 10.0, 0.0));
        assert_eq!(clamp_center((-2816.0 - 10.0, 0.0), 1.0, map, win), (2816.0 - 10.0, 0.0));
        // Map shorter than the view: centred north-south, east-west kept.
        assert_eq!(clamp_center((500.0, 500.0), 4.0, map, win), (500.0, 0.0));
        assert_eq!(clamp_center((f32::NAN, f32::INFINITY), 1.0, map, win), (0.0, 0.0));
        assert_eq!(pixel_to_world(0.0, 0.0, map), (-2815.5, 1023.5));
        assert_eq!(pixel_to_world(5631.0, 2047.0, map), (2815.5, -1023.5));
    }

    #[test]
    fn camera_height_follows_the_visible_width() {
        // 200 map pixels across (`europe_x8`): 340; 100 (`europe_max`): 170; closest zoom in 1600 pixels: 100 × 1.7.
        assert!((camera_height(0.125, 1600.0) - 340.0).abs() < 1e-3);
        assert!((camera_height(0.0625, 1600.0) - 170.0).abs() < 1e-3);
        assert!((camera_height(1.0 / MAX_MAGNIFICATION, 1600.0) - 170.0).abs() < 1e-3);
    }

    #[test]
    fn border_fade_height_stays_inside_the_oracle_bounds() {
        // `europe_x8`: province lines (fade 200..300) at full strength; `europe_x2`: no state lines (fade 400..500).
        assert!(border_fade_height(0.125, 1600.0) <= 200.0);
        assert!(border_fade_height(0.5, 1600.0) >= 500.0);
        assert!((border_fade_height(0.25, 1600.0) - 320.0).abs() < 1e-3);
    }

    #[test]
    fn wrap_keeps_positions_inside_the_map_span() {
        let w = 5632;
        assert_eq!(wrap_x(0.0, w), 0.0);
        assert_eq!(wrap_x(2815.5, w), 2815.5);
        assert_eq!(wrap_x(2816.5, w), -2815.5, "just past the east edge is the west edge");
        assert_eq!(wrap_x(-2816.5, w), 2815.5);
        assert_eq!(wrap_x(3.0 * 5632.0 + 1.0, w), 1.0);
        assert_eq!(wrap_x(f32::NAN, w), 0.0);
        assert_eq!(wrap_x(7.0, 0), 0.0);
        for x in [-100_000.0f32, -2816.0, -1.0, 0.25, 2816.0, 99_999.0] {
            let wrapped = wrap_x(x, w);
            assert!((-2816.0..=2816.0).contains(&wrapped), "{x} -> {wrapped}");
            assert_eq!((x - wrapped).rem_euclid(5632.0), 0.0, "{x} moved by whole map widths");
        }
    }
}
