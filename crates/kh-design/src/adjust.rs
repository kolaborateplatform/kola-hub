//! Non destructive picture settings: crop, quarter turns, mirror, brightness, contrast and black and white.
//!
//! Every field is a whole number, so a saved design compares exactly and a damaged file cannot hold a
//! fraction, `NaN` or infinity: the reader refuses those before any limit is checked.

use serde::{Deserialize, Serialize};

use crate::error::DesignError;

/// Crop sides are thousandths of the turned picture.
pub const CROP_FULL: i32 = 1_000;
/// The most that two opposite crop sides may take together, so at least 5% of the picture stays.
pub const MAX_CROP_PAIR: i32 = 950;
/// Quarter turns run 0 to 3.
pub const MAX_TURN: i32 = 3;
/// Brightness and contrast run from minus this to plus this.
pub const MAX_TONE: i32 = 100;

/// How a picture is cut, turned and toned. The picture file itself is never changed.
///
/// The picture is turned first (`turn` quarter turns clockwise), then mirrored left to right when `mirror`
/// is set, then cut by the crop sides, which are measured on that turned picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PictureAdjust {
    /// Thousandths cut from the left side.
    pub crop_left: i32,
    /// Thousandths cut from the top.
    pub crop_top: i32,
    /// Thousandths cut from the right side.
    pub crop_right: i32,
    /// Thousandths cut from the bottom.
    pub crop_bottom: i32,
    /// Quarter turns clockwise, 0 to 3.
    pub turn: i32,
    /// Flipped left to right, after the turn.
    pub mirror: bool,
    /// From -100 (darker) to 100 (lighter). 0 changes nothing.
    pub brightness: i32,
    /// From -100 (flatter) to 100 (stronger). 0 changes nothing.
    pub contrast: i32,
    /// Shown in shades of grey.
    pub mono: bool,
}

impl PictureAdjust {
    /// True when nothing is changed, which is how every older design reads.
    pub fn is_default(&self) -> bool {
        *self == PictureAdjust::default()
    }

    /// Checks every field against its limit.
    pub fn check(&self) -> Result<(), DesignError> {
        let side = |value: i32, what: &'static str| {
            if (0..=CROP_FULL).contains(&value) {
                Ok(())
            } else {
                Err(DesignError::OutOfRange {
                    what,
                    min: 0,
                    max: CROP_FULL,
                })
            }
        };
        side(self.crop_left, "the left crop of a picture")?;
        side(self.crop_top, "the top crop of a picture")?;
        side(self.crop_right, "the right crop of a picture")?;
        side(self.crop_bottom, "the bottom crop of a picture")?;
        if self.crop_left + self.crop_right > MAX_CROP_PAIR {
            return Err(DesignError::OutOfRange {
                what: "the left and right crop of a picture together",
                min: 0,
                max: MAX_CROP_PAIR,
            });
        }
        if self.crop_top + self.crop_bottom > MAX_CROP_PAIR {
            return Err(DesignError::OutOfRange {
                what: "the top and bottom crop of a picture together",
                min: 0,
                max: MAX_CROP_PAIR,
            });
        }
        if !(0..=MAX_TURN).contains(&self.turn) {
            return Err(DesignError::OutOfRange {
                what: "the quarter turns of a picture",
                min: 0,
                max: MAX_TURN,
            });
        }
        for (value, what) in [
            (self.brightness, "the brightness of a picture"),
            (self.contrast, "the contrast of a picture"),
        ] {
            if !(-MAX_TONE..=MAX_TONE).contains(&value) {
                return Err(DesignError::OutOfRange {
                    what,
                    min: -MAX_TONE,
                    max: MAX_TONE,
                });
            }
        }
        Ok(())
    }
}
