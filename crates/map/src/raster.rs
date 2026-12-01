//! A rectangular grid of values, rows top to bottom.

/// Row-major grid; `(0, 0)` is the top-left pixel, as the image is seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raster<T> {
    width: u32,
    height: u32,
    data: Vec<T>,
}

impl<T> Raster<T> {
    /// `None` if `data` does not hold exactly `width × height` values.
    pub fn from_vec(width: u32, height: u32, data: Vec<T>) -> Option<Self> {
        let expected = (width as usize).checked_mul(height as usize)?;
        (data.len() == expected).then_some(Raster { width, height, data })
    }

    /// A grid with `f(x, y)` at every cell, rows from the top.
    pub fn from_fn(width: u32, height: u32, mut f: impl FnMut(u32, u32) -> T) -> Self {
        let mut data = Vec::with_capacity(width as usize * height as usize);
        for y in 0..height {
            for x in 0..width {
                data.push(f(x, y));
            }
        }
        Raster { width, height, data }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// All values, row by row from the top.
    pub fn as_slice(&self) -> &[T] {
        &self.data
    }

    pub fn into_vec(self) -> Vec<T> {
        self.data
    }

    fn index(&self, x: u32, y: u32) -> Option<usize> {
        (x < self.width && y < self.height).then(|| y as usize * self.width as usize + x as usize)
    }

    /// The value at column `x`, row `y` (from the top), or `None` outside the grid.
    pub fn get(&self, x: u32, y: u32) -> Option<&T> {
        self.index(x, y).and_then(|i| self.data.get(i))
    }

    /// Row `y` (from the top), or `None` outside the grid.
    pub fn row(&self, y: u32) -> Option<&[T]> {
        if y >= self.height {
            return None;
        }
        let w = self.width as usize;
        let start = y as usize * w;
        self.data.get(start..start + w)
    }

    /// A grid of the same size with `f` applied to every value.
    pub fn map<U>(&self, f: impl FnMut(&T) -> U) -> Raster<U> {
        Raster { width: self.width, height: self.height, data: self.data.iter().map(f).collect() }
    }
}
