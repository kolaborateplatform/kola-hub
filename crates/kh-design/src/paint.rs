//! Colours, gradients and stroke styles. A colour is one string in a saved design: a brand name or a hex code.

use serde::{Deserialize, Serialize};

use crate::error::DesignError;

/// Most stops in one gradient.
pub const MAX_GRADIENT_STOPS: usize = 16;

/// A colour: one of the brand colours, or any red, green, blue and see-through value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Colour {
    /// Main green.
    Green,
    /// Dark green.
    GreenDark,
    /// Pale green.
    GreenLight,
    /// Grey.
    Grey,
    /// Yellow accent.
    Yellow,
    /// Paper white.
    #[default]
    White,
    /// Black.
    Black,
    /// Any colour. `a` is 255 for solid and 0 for invisible.
    Rgba {
        /// Red.
        r: u8,
        /// Green.
        g: u8,
        /// Blue.
        b: u8,
        /// How solid it is.
        a: u8,
    },
}

const BRAND: [(&str, Colour); 7] = [
    ("green", Colour::Green),
    ("greenDark", Colour::GreenDark),
    ("greenLight", Colour::GreenLight),
    ("grey", Colour::Grey),
    ("yellow", Colour::Yellow),
    ("white", Colour::White),
    ("black", Colour::Black),
];

impl From<Colour> for String {
    fn from(colour: Colour) -> String {
        if let Colour::Rgba { r, g, b, a } = colour {
            return if a == u8::MAX {
                format!("#{r:02x}{g:02x}{b:02x}")
            } else {
                format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
            };
        }
        BRAND
            .iter()
            .find(|(_, c)| *c == colour)
            .map_or_else(String::new, |(name, _)| (*name).to_owned())
    }
}

impl TryFrom<String> for Colour {
    type Error = String;

    fn try_from(text: String) -> Result<Colour, String> {
        if let Some((_, colour)) = BRAND.iter().find(|(name, _)| *name == text) {
            return Ok(*colour);
        }
        let hex = text
            .strip_prefix('#')
            .filter(|h| (h.len() == 6 || h.len() == 8) && h.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| "a colour is a brand name or a code like #1a2b3c".to_owned())?;
        let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).map_err(|e| e.to_string());
        Ok(Colour::Rgba {
            r: byte(0)?,
            g: byte(2)?,
            b: byte(4)?,
            a: if hex.len() == 8 { byte(6)? } else { u8::MAX },
        })
    }
}

/// One colour of a gradient, at a place along it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
    /// Where along the gradient, in thousandths, 0 to 1000.
    pub offset: i32,
    /// The colour there.
    pub color: Colour,
}

/// A blend of colours across the box of an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Gradient {
    /// A straight blend. 0 runs left to right, 900 top to bottom (tenths of a degree).
    Linear {
        /// Direction, in tenths of a degree from 0 to 3599.
        angle: i32,
        /// The colours, from 2 to 16.
        stops: Vec<Stop>,
    },
    /// A round blend, from the middle outwards.
    Radial {
        /// Middle, across, in thousandths of the box.
        cx: i32,
        /// Middle, down, in thousandths of the box.
        cy: i32,
        /// Size, in thousandths of the box.
        radius: i32,
        /// The colours, from 2 to 16.
        stops: Vec<Stop>,
    },
}

/// What fills or outlines a shape: a colour or a gradient.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Paint {
    /// One colour.
    Solid(Colour),
    /// A blend.
    Gradient(Gradient),
}

impl From<Colour> for Paint {
    fn from(colour: Colour) -> Paint {
        Paint::Solid(colour)
    }
}

fn bad(reason: &'static str) -> DesignError {
    DesignError::Invalid(reason)
}

impl Paint {
    /// Checks a gradient against its limits. A solid colour always passes.
    pub fn check(&self) -> Result<(), DesignError> {
        let (stops, ok) = match self {
            Paint::Solid(_) => return Ok(()),
            Paint::Gradient(Gradient::Linear { angle, stops }) => {
                (stops, (0..3600).contains(angle))
            }
            Paint::Gradient(Gradient::Radial {
                cx,
                cy,
                radius,
                stops,
            }) => (
                stops,
                (-1000..=2000).contains(cx)
                    && (-1000..=2000).contains(cy)
                    && (1..=2000).contains(radius),
            ),
        };
        if !ok {
            return Err(bad("a gradient direction or size is out of range"));
        }
        if !(2..=MAX_GRADIENT_STOPS).contains(&stops.len()) {
            return Err(bad("a gradient needs from 2 to 16 colours"));
        }
        let mut last = 0;
        for stop in stops {
            if !(last..=1000).contains(&stop.offset) {
                return Err(bad(
                    "gradient colours must be in order, from 0 to 1000 along",
                ));
            }
            last = stop.offset;
        }
        Ok(())
    }
}

/// How the end of an open line looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Cap {
    /// Cut square at the end point.
    #[default]
    Butt,
    /// Rounded past the end point.
    Round,
    /// Square, going past the end point.
    Square,
}

/// How a corner of an outline looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Join {
    /// Sharp corner.
    #[default]
    Miter,
    /// Rounded corner.
    Round,
    /// Cut corner.
    Bevel,
}

/// Which parts of a crossing path count as inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FillRule {
    /// Inside when the path winds round it.
    #[default]
    Nonzero,
    /// Inside when a line out of it crosses the path an odd number of times.
    Evenodd,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_strings_round_trip() {
        for text in ["green", "greenDark", "black", "#1a2b3c", "#1a2b3c80"] {
            let c = Colour::try_from(text.to_owned()).expect("parses");
            assert_eq!(String::from(c), text);
        }
        let upper = Colour::try_from("#AABBCCFF".to_owned()).expect("parses");
        assert_eq!(String::from(upper), "#aabbcc");
        for bad in ["", "#12", "#12345g", "red", "#1234567", "# 123456"] {
            assert!(Colour::try_from(bad.to_owned()).is_err(), "{bad}");
        }
    }
}
