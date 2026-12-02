//! Province id of every pixel, read from `provinces.bmp`, and the borders between provinces.
//!
//! A pixel belongs to the province whose colour in `definition.csv` equals the pixel colour. Pixels of a colour that
//! no province has are kept as "no province" and listed in [`ProvinceMap::unknown_colors`]; how the original treats
//! them is not measured.

use std::collections::{BTreeMap, HashMap};

use data::provinces::{ProvinceId, Provinces};

use crate::raster::Raster;

/// Value stored in [`ProvinceMap::ids`] for a pixel whose colour belongs to no province.
pub const NO_PROVINCE: u32 = u32::MAX;

/// Inclusive pixel bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelBox {
    pub min_x: u32,
    pub min_y: u32,
    pub max_x: u32,
    pub max_y: u32,
}

/// Size and extent of one province on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProvinceExtent {
    pub pixels: u64,
    pub bounds: PixelBox,
}

/// A colour on the bitmap that no province in `definition.csv` has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownColor {
    pub color: [u8; 3],
    pub pixels: u64,
    /// First pixel of that colour in reading order (rows from the top, left to right).
    pub first: (u32, u32),
}

/// Two provinces that touch, `a < b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Border {
    pub a: ProvinceId,
    pub b: ProvinceId,
    /// Number of pixel edges between them: pairs of horizontally or vertically adjacent pixels, one in each province.
    pub contacts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvinceMap {
    ids: Raster<u32>,
    /// Pixel count and bounds of every province that has pixels, by id.
    pub extents: BTreeMap<ProvinceId, ProvinceExtent>,
    /// Colours with no province, sorted by colour.
    pub unknown_colors: Vec<UnknownColor>,
    /// Provinces in `definition.csv` without a single pixel, sorted.
    pub missing: Vec<ProvinceId>,
}

impl ProvinceMap {
    /// Assigns every pixel of a colour bitmap to its province.
    pub fn build(pixels: &Raster<[u8; 3]>, provinces: &Provinces) -> ProvinceMap {
        // Lookup only, never iterated, so the hash order cannot influence anything.
        let lookup: HashMap<[u8; 3], u32> =
            provinces.by_color.iter().filter(|(_, id)| id.0 != NO_PROVINCE).map(|(c, id)| (*c, id.0)).collect();

        // Runs of one colour are long, so remember the last lookup.
        let mut last: Option<([u8; 3], u32)> = None;
        let ids = pixels.map(|color| match last {
            Some((c, id)) if c == *color => id,
            _ => {
                let id = lookup.get(color).copied().unwrap_or(NO_PROVINCE);
                last = Some((*color, id));
                id
            }
        });

        let mut extents: BTreeMap<ProvinceId, ProvinceExtent> = BTreeMap::new();
        let mut unknown: BTreeMap<[u8; 3], UnknownColor> = BTreeMap::new();
        for y in 0..ids.height() {
            let (Some(id_row), Some(color_row)) = (ids.row(y), pixels.row(y)) else { break };
            // Walk the row in runs of one id; each run updates its province once.
            let mut x0 = 0usize;
            while x0 < id_row.len() {
                let id = id_row[x0];
                let run = id_row[x0..].iter().take_while(|&&v| v == id).count();
                let x1 = x0 + run - 1;
                // Columns are below the `u32` width.
                let (first, last) = (x0 as u32, x1 as u32);
                if id == NO_PROVINCE {
                    for (x, color) in (first..).zip(&color_row[x0..=x1]) {
                        unknown.entry(*color).and_modify(|u| u.pixels += 1).or_insert(UnknownColor {
                            color: *color,
                            pixels: 1,
                            first: (x, y),
                        });
                    }
                } else {
                    extents
                        .entry(ProvinceId(id))
                        .and_modify(|e| {
                            e.pixels += run as u64;
                            let b = &mut e.bounds;
                            b.min_x = b.min_x.min(first);
                            b.max_x = b.max_x.max(last);
                            b.max_y = y;
                        })
                        .or_insert(ProvinceExtent {
                            pixels: run as u64,
                            bounds: PixelBox { min_x: first, min_y: y, max_x: last, max_y: y },
                        });
                }
                x0 = x1 + 1;
            }
        }

        let missing = provinces.by_id.keys().filter(|id| !extents.contains_key(id)).copied().collect();
        ProvinceMap { ids, extents, unknown_colors: unknown.into_values().collect(), missing }
    }

    pub fn width(&self) -> u32 {
        self.ids.width()
    }

    pub fn height(&self) -> u32 {
        self.ids.height()
    }

    /// The raw grid: the province id number of every pixel, or [`NO_PROVINCE`]. For fast whole-map passes; use
    /// [`ProvinceMap::province_at`] for single lookups.
    pub fn ids(&self) -> &Raster<u32> {
        &self.ids
    }

    /// Province at column `x`, row `y` (from the top); `None` outside the map or on an unknown colour.
    pub fn province_at(&self, x: u32, y: u32) -> Option<ProvinceId> {
        self.ids.get(x, y).filter(|id| **id != NO_PROVINCE).map(|id| ProvinceId(*id))
    }

    /// Borders inside the image, sorted by `(a, b)`.
    ///
    /// Only pixels next to each other horizontally or vertically count; pixels of unknown colour border nothing.
    /// The map wraps east-west on screen (oracle M1); the borders across that seam are in
    /// [`ProvinceMap::seam_borders`].
    pub fn borders(&self) -> Vec<Border> {
        let mut counts: HashMap<(u32, u32), u32> = HashMap::new();
        let (w, h) = (self.width(), self.height());
        for y in 0..h {
            let Some(row) = self.ids.row(y) else { break };
            let below = self.ids.row(y + 1);
            for x in 0..w as usize {
                let here = row[x];
                if let Some(&right) = row.get(x + 1) {
                    count_pair(&mut counts, here, right);
                }
                if let Some(&down) = below.and_then(|r| r.get(x)) {
                    count_pair(&mut counts, here, down);
                }
            }
        }
        sorted_borders(counts)
    }

    /// Borders between the last column and the first, as if the map wrapped around horizontally, sorted by
    /// `(a, b)`. The map wraps east-west on screen (oracle M1, `docs/CANON.md`); these pairs are still kept apart from
    /// [`ProvinceMap::borders`] because whether the game treats them as adjacent (movement, supply) is not measured.
    pub fn seam_borders(&self) -> Vec<Border> {
        let mut counts: HashMap<(u32, u32), u32> = HashMap::new();
        let w = self.width();
        if w > 1 {
            for y in 0..self.height() {
                if let (Some(&left), Some(&right)) = (self.ids.get(0, y), self.ids.get(w - 1, y)) {
                    count_pair(&mut counts, right, left);
                }
            }
        }
        sorted_borders(counts)
    }
}

fn count_pair(counts: &mut HashMap<(u32, u32), u32>, p: u32, q: u32) {
    if p == q || p == NO_PROVINCE || q == NO_PROVINCE {
        return;
    }
    let key = if p < q { (p, q) } else { (q, p) };
    *counts.entry(key).or_insert(0) += 1;
}

fn sorted_borders(counts: HashMap<(u32, u32), u32>) -> Vec<Border> {
    let mut out: Vec<Border> =
        counts.into_iter().map(|((a, b), contacts)| Border { a: ProvinceId(a), b: ProvinceId(b), contacts }).collect();
    out.sort_unstable();
    out
}
