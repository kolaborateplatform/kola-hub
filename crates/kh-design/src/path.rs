//! Paths: subpaths of straight and cubic segments. Points are whole hundredths of a millimetre,
//! measured from the top left of the item that holds the path.

use serde::{Deserialize, Serialize};

use crate::error::DesignError;

/// Hundredths of a millimetre in one item unit (a tenth of a millimetre).
pub const PATH_SCALE: i64 = 10;
/// Most points in one path.
pub const MAX_PATH_POINTS: usize = 5_000;
/// Most subpaths in one path.
pub const MAX_SUBPATHS: usize = 256;
/// Largest path coordinate, either way, before the engine moves the points to fit the item box.
pub const MAX_PATH_COORD: i32 = 200_000;

/// One piece of a subpath, ending at a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Segment {
    /// A straight line to `[x, y]`.
    Line([i32; 2]),
    /// A curve with two handles: `[c1x, c1y, c2x, c2y, x, y]`.
    Cubic([i32; 6]),
}

impl Segment {
    /// The point the segment ends at.
    pub fn end(&self) -> [i32; 2] {
        match *self {
            Segment::Line(p) => p,
            Segment::Cubic([.., x, y]) => [x, y],
        }
    }

    fn coords(&self) -> &[i32] {
        match self {
            Segment::Line(p) => p,
            Segment::Cubic(p) => p,
        }
    }

    fn coords_mut(&mut self) -> &mut [i32] {
        match self {
            Segment::Line(p) => p,
            Segment::Cubic(p) => p,
        }
    }
}

/// A run of segments from a start point, open or closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subpath {
    /// True when the last point is joined back to the start by a straight line.
    pub closed: bool,
    /// Where it starts.
    pub start: [i32; 2],
    /// What follows, at least one.
    pub segments: Vec<Segment>,
}

/// Points in all the subpaths: each start and each segment end.
pub fn point_count(subpaths: &[Subpath]) -> usize {
    subpaths.iter().map(|s| 1 + s.segments.len()).sum()
}

/// Checks counts and coordinates of a path.
pub fn check(subpaths: &[Subpath]) -> Result<(), DesignError> {
    if subpaths.is_empty() {
        return Err(DesignError::Invalid("a path needs at least one subpath"));
    }
    if subpaths.len() > MAX_SUBPATHS {
        return Err(DesignError::OverLimit {
            what: "the number of subpaths in a path",
            limit: MAX_SUBPATHS,
        });
    }
    let mut points = 0usize;
    for sub in subpaths {
        if sub.segments.is_empty() {
            return Err(DesignError::Invalid("a subpath needs at least one segment"));
        }
        points += 1 + sub.segments.len();
        if points > MAX_PATH_POINTS {
            return Err(DesignError::OverLimit {
                what: "the number of points in a path",
                limit: MAX_PATH_POINTS,
            });
        }
        let coords = sub
            .start
            .iter()
            .chain(sub.segments.iter().flat_map(|s| s.coords()));
        for &c in coords {
            if !(-MAX_PATH_COORD..=MAX_PATH_COORD).contains(&c) {
                return Err(DesignError::OutOfRange {
                    what: "a point of a path",
                    min: -MAX_PATH_COORD,
                    max: MAX_PATH_COORD,
                });
            }
        }
    }
    Ok(())
}

/// The smallest box (min x, min y, max x, max y) holding every point and handle, or none when empty.
pub fn hull(subpaths: &[Subpath]) -> Option<[i64; 4]> {
    let mut out: Option<[i64; 4]> = None;
    let mut add = |x: i32, y: i32| {
        let (x, y) = (i64::from(x), i64::from(y));
        out = Some(match out {
            None => [x, y, x, y],
            Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
        });
    };
    for sub in subpaths {
        add(sub.start[0], sub.start[1]);
        for seg in &sub.segments {
            for pair in seg.coords().chunks_exact(2) {
                add(pair[0], pair[1]);
            }
        }
    }
    out
}

/// Adds `(dx, dy)` to every coordinate.
pub fn shift(subpaths: &mut [Subpath], dx: i64, dy: i64) {
    let apply = |c: &mut i32, d: i64| {
        *c = i32::try_from(i64::from(*c) + d).unwrap_or(if d < 0 { i32::MIN } else { i32::MAX });
    };
    for sub in subpaths {
        apply(&mut sub.start[0], dx);
        apply(&mut sub.start[1], dy);
        for seg in &mut sub.segments {
            for pair in seg.coords_mut().chunks_exact_mut(2) {
                apply(&mut pair[0], dx);
                apply(&mut pair[1], dy);
            }
        }
    }
}
