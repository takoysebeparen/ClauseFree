//! Country colours for the political map.
//!
//! Rendering only: floating point is allowed here, it never feeds back into the simulation.

use data::Color;
use data::countries::CountryDef;

/// Converts `hsv { h s v }` with components in `0..=1` to 8-bit RGB, using the standard HSV model (hue in sixths of
/// a turn). Components outside `0..=1` are clamped; a hue of exactly 1 is the same as 0.
///
/// **Guess (`docs/CANON.md`, "Country colours"):** the game's own conversion is not documented; the standard model
/// is assumed until a screenshot comparison says otherwise.
pub fn hsv_to_rgb(h: f64, s: f64, v: f64) -> [u8; 3] {
    let clamp = |x: f64| if x.is_nan() { 0.0 } else { x.clamp(0.0, 1.0) };
    let (h, s, v) = (clamp(h), clamp(s), clamp(v));
    let sector = (h * 6.0) % 6.0;
    let c = v * s;
    let x = c * (1.0 - ((sector % 2.0) - 1.0).abs());
    let (r, g, b) = match sector as u8 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let to_byte = |f: f64| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [to_byte(r), to_byte(g), to_byte(b)]
}

/// A colour from the game files as 8-bit RGB.
pub fn to_rgb(color: Color) -> [u8; 3] {
    match color {
        Color::Rgb(rgb) => rgb,
        Color::Hsv([h, s, v]) => {
            let f = |x: common::Fixed| x.raw() as f64 / common::Fixed::SCALE as f64;
            hsv_to_rgb(f(h), f(s), f(v))
        }
    }
}

/// The colour a country is painted with on the political map.
///
/// **Guess (`docs/CANON.md`, "Country colours"):** `color` from `common/countries/colors.txt` first (a table of colours
/// only, which suggests it is the one used for display), the `color` of the country file if `colors.txt` has none. To
/// be checked against screenshots of the original.
pub fn political_color(def: &CountryDef) -> Option<[u8; 3]> {
    def.map_color.or(def.file_color).map(to_rgb)
}
