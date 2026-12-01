//! Page sizes. Every number is a whole count of tenths of a millimetre.

use serde::{Deserialize, Serialize};

/// Width and height of the square page.
const SQUARE_SIDE: i32 = 2000;

/// The paper or picture size of a design.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PageSize {
    /// A5 paper.
    A5,
    /// A4 paper.
    #[default]
    A4,
    /// A3 paper.
    A3,
    /// A square social picture.
    Square,
}

impl PageSize {
    /// Width and height in tenths of a millimetre. `landscape` turns paper on its side and does nothing
    /// to the square.
    pub fn dimensions(self, landscape: bool) -> (i32, i32) {
        let (w, h) = match self {
            PageSize::A5 => (1480, 2100),
            PageSize::A4 => (2100, 2970),
            PageSize::A3 => (2970, 4200),
            PageSize::Square => return (SQUARE_SIDE, SQUARE_SIDE),
        };
        if landscape { (h, w) } else { (w, h) }
    }

    /// The saved picture size in pixels: 300 dots per inch for paper, 1080 for the square.
    pub fn pixels(self, landscape: bool) -> (u32, u32) {
        const SQUARE_PIXELS: u32 = 1080;
        const DOTS_PER_INCH: i64 = 300;
        const TENTH_MM_PER_INCH: i64 = 254;
        if self == PageSize::Square {
            return (SQUARE_PIXELS, SQUARE_PIXELS);
        }
        let (w, h) = self.dimensions(landscape);
        let px = |units: i32| {
            let scaled = i64::from(units) * DOTS_PER_INCH;
            // Rounded to the nearest pixel.
            u32::try_from((scaled + TENTH_MM_PER_INCH / 2) / TENTH_MM_PER_INCH).unwrap_or(0)
        };
        (px(w), px(h))
    }
}
