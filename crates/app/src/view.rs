//! Camera arithmetic and command-line options, kept free of Bevy so that they can be tested headless.

use std::path::PathBuf;

/// Size of the window when none is given.
pub const DEFAULT_WINDOW: (u32, u32) = (1600, 900);
/// Closest zoom: one map pixel covers this many screen pixels.
pub const MAX_MAGNIFICATION: f32 = 16.0;
/// Frames rendered before an automatic screenshot, so that the map texture is on the GPU.
pub const SCREENSHOT_AFTER_FRAMES: u32 = 30;

/// Which painted view is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapMode {
    /// Terrain, colour map, relief and water (`render::terrain`).
    #[default]
    Terrain,
    /// Owners' colours and borders (`render::political`).
    Political,
}

impl MapMode {
    pub fn next(self) -> MapMode {
        match self {
            MapMode::Terrain => MapMode::Political,
            MapMode::Political => MapMode::Terrain,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Options {
    /// The view shown first (and the one `--export` writes).
    pub mode: MapMode,
    /// Write the painted political map (full size) to this PNG and exit, without opening a window.
    pub export: Option<PathBuf>,
    /// Open the window, take a screenshot into this PNG after a few frames and exit.
    pub screenshot: Option<PathBuf>,
    /// Window size in physical pixels.
    pub window: Option<(u32, u32)>,
    /// Centre the camera on this province.
    pub focus: Option<u32>,
    /// Map pixels per screen pixel (1 = one to one, 0.25 = four times magnified). Default: the whole map fits.
    pub scale: Option<f32>,
}

pub const USAGE: &str = "usage: clausefree [--mode terrain|political] [--export map.png] [--screenshot shot.png] \
[--window 1600x900] [--focus <province id>] [--scale <map pixels per screen pixel>]\n\
In the window, M switches between the terrain and the political view.\n\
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
                o.mode = match v.as_str() {
                    "terrain" => MapMode::Terrain,
                    "political" => MapMode::Political,
                    _ => return Err(format!("--mode {v}: expected terrain or political")),
                };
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
            "-h" | "--help" => return Err(USAGE.to_string()),
            other => return Err(format!("unknown argument {other}\n{USAGE}")),
        }
    }
    Ok(o)
}

/// Scale (map pixels per screen pixel) at which the whole map fits in the window.
pub fn fit_scale(map: (u32, u32), window: (f32, f32)) -> f32 {
    let (w, h) = (window.0.max(1.0), window.1.max(1.0));
    (map.0 as f32 / w).max(map.1 as f32 / h).max(1.0 / MAX_MAGNIFICATION)
}

/// Keeps the scale between the closest zoom and "whole map fits".
pub fn clamp_scale(scale: f32, map: (u32, u32), window: (f32, f32)) -> f32 {
    let lo = 1.0 / MAX_MAGNIFICATION;
    let hi = fit_scale(map, window).max(lo);
    if scale.is_finite() { scale.clamp(lo, hi) } else { hi }
}

/// Keeps the camera centre (world units, origin at the map centre, y up) so that the view does not leave the map;
/// if the view is wider (or taller) than the map, the map is centred. The map does not wrap around: whether the
/// original wraps is still to be observed (`docs/M6_MAP.md`).
pub fn clamp_center(center: (f32, f32), scale: f32, map: (u32, u32), window: (f32, f32)) -> (f32, f32) {
    let axis = |c: f32, map_len: u32, win_len: f32| {
        let half_map = map_len as f32 / 2.0;
        let half_view = win_len * scale / 2.0;
        if half_view >= half_map { 0.0 } else { c.clamp(-half_map + half_view, half_map - half_view) }
    };
    (axis(center.0, map.0, window.0), axis(center.1, map.1, window.1))
}

/// World position (origin at the map centre, y up) of the centre of map pixel `(x, y)` (origin top-left, y down).
pub fn pixel_to_world(x: f32, y: f32, map: (u32, u32)) -> (f32, f32) {
    (x + 0.5 - map.0 as f32 / 2.0, map.1 as f32 / 2.0 - (y + 0.5))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn parses_all_options() {
        let o = parse_args(args("--export a.png --screenshot b.png --window 800x600 --focus 42 --scale 0.5"))
            .expect("valid");
        assert_eq!(o.export, Some(PathBuf::from("a.png")));
        assert_eq!(o.screenshot, Some(PathBuf::from("b.png")));
        assert_eq!((o.window, o.focus, o.scale), (Some((800, 600)), Some(42), Some(0.5)));
        assert_eq!(o.mode, MapMode::Terrain, "terrain unless asked");
        assert_eq!(parse_args(args("--mode political")).map(|o| o.mode), Ok(MapMode::Political));
        assert_eq!(MapMode::Terrain.next().next(), MapMode::Terrain);
        assert_eq!(parse_args(Vec::new()), Ok(Options::default()));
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
            "--export",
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
        // At scale 1 the view is 1600 × 900: x stays within ±(2816 − 800), y within ±(1024 − 450).
        assert_eq!(clamp_center((10_000.0, -10_000.0), 1.0, map, win), (2016.0, -574.0));
        assert_eq!(clamp_center((5.0, 5.0), 1.0, map, win), (5.0, 5.0));
        // Whole map in view: centred.
        assert_eq!(clamp_center((500.0, 500.0), 4.0, map, win), (0.0, 0.0));
        assert_eq!(pixel_to_world(0.0, 0.0, map), (-2815.5, 1023.5));
        assert_eq!(pixel_to_world(5631.0, 2047.0, map), (2815.5, -1023.5));
    }
}
