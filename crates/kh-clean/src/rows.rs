//! Steps that look at numbers and rows: keep only matching rows, and mark numbers outside a range.

use crate::apply::{Flag, Grid, Reason, StepError};
use crate::steps::RowTest;
use crate::values::parse_number;

/// One limit of a range: empty means none, otherwise it must read as a number.
fn bound(text: &str) -> Result<Option<f64>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    parse_number(text)
        .and_then(|n| n.parse::<f64>().ok())
        .filter(|n| n.is_finite())
        .map(Some)
        .ok_or_else(|| format!("\"{text}\" is not a number"))
}

/// Reads and checks both limits. At least one must be given and the low one must not pass the high one.
fn limits(min: &str, max: &str) -> Result<(Option<f64>, Option<f64>), String> {
    let (low, high) = (bound(min)?, bound(max)?);
    match (low, high) {
        (None, None) => Err("give a lowest number, a highest number, or both".into()),
        (Some(l), Some(h)) if l > h => Err("the lowest number is higher than the highest".into()),
        _ => Ok((low, high)),
    }
}

/// Checks the limits of a range step before it is saved or run.
pub(crate) fn check_range(min: &str, max: &str) -> Result<(), String> {
    limits(min, max).map(|_| ())
}

fn number_of(cell: &str) -> Option<f64> {
    parse_number(cell)
        .and_then(|n| n.parse::<f64>().ok())
        .filter(|n| n.is_finite())
}

fn inside(n: f64, low: Option<f64>, high: Option<f64>) -> bool {
    low.is_none_or(|l| n >= l) && high.is_none_or(|h| n <= h)
}

/// Whether `hay` holds `needle`, with capitals counting only when `match_case` is set.
pub(crate) fn contains_text(hay: &str, needle: &str, match_case: bool) -> bool {
    if match_case {
        hay.contains(needle)
    } else {
        hay.to_lowercase().contains(&needle.to_lowercase())
    }
}

fn passes(cell: &str, test: &RowTest, range: (Option<f64>, Option<f64>)) -> bool {
    match test {
        RowTest::Equals { text, match_case } => {
            let (a, b) = (cell.trim(), text.trim());
            if *match_case {
                a == b
            } else {
                a.to_lowercase() == b.to_lowercase()
            }
        }
        RowTest::Contains { text, match_case } => contains_text(cell, text, *match_case),
        RowTest::IsEmpty => cell.trim().is_empty(),
        RowTest::NumberRange { .. } => number_of(cell).is_some_and(|n| inside(n, range.0, range.1)),
    }
}

/// Removes the rows whose cell in `col` fails the test.
pub(crate) fn keep_rows(grid: &mut Grid, col: usize, test: &RowTest) -> Result<(), StepError> {
    let range = match test {
        RowTest::NumberRange { min, max } => limits(min, max).map_err(StepError::Invalid)?,
        _ => (None, None),
    };
    let keep: Vec<bool> = grid.cols[col]
        .iter()
        .map(|cell| passes(cell, test, range))
        .collect();
    grid.keep_rows(&keep);
    Ok(())
}

/// Flags numbers outside the range. Empty cells and text are left for other steps.
pub(crate) fn flag_outside(
    grid: &Grid,
    col: usize,
    min: &str,
    max: &str,
    flags: &mut Vec<Flag>,
) -> Result<(), StepError> {
    let (low, high) = limits(min, max).map_err(StepError::Invalid)?;
    for (row, cell) in grid.cols[col].iter().enumerate() {
        if number_of(cell).is_some_and(|n| !inside(n, low, high)) {
            flags.push(Flag {
                source_row: grid.ids[row],
                column: grid.names[col].clone(),
                value: cell.clone(),
                reason: Reason::OutsideRange,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(values: &[&str]) -> Grid {
        Grid {
            names: vec!["n".into()],
            cols: vec![values.iter().map(|v| (*v).to_owned()).collect()],
            ids: (0..values.len()).collect(),
        }
    }

    #[test]
    fn range_limits_are_checked() {
        assert!(check_range("1", "").is_ok());
        assert!(check_range("UGX 1,000", "5000").is_ok());
        assert!(check_range("", "").is_err());
        assert!(check_range("9", "2").is_err());
        assert!(check_range("abc", "2").is_err());
        assert!(check_range("NaN", "").is_err());
    }

    #[test]
    fn keeps_a_number_range_and_drops_text() {
        let mut g = grid(&["5", "50", "x", "", "10"]);
        let test = RowTest::NumberRange {
            min: "5".into(),
            max: "10".into(),
        };
        keep_rows(&mut g, 0, &test).unwrap();
        assert_eq!(g.cols[0], ["5", "10"]);
        assert_eq!(g.ids, [0, 4]);
    }

    #[test]
    fn keeps_by_equals_contains_and_empty() {
        let mut g = grid(&[" Lira ", "lira", "Gulu", ""]);
        let eq = RowTest::Equals {
            text: "lira".into(),
            match_case: false,
        };
        keep_rows(&mut g, 0, &eq).unwrap();
        assert_eq!(g.ids, [0, 1]);
        let mut g = grid(&["Lira", "lira", "Gulu"]);
        let eq = RowTest::Equals {
            text: "lira".into(),
            match_case: true,
        };
        keep_rows(&mut g, 0, &eq).unwrap();
        assert_eq!(g.ids, [1]);
        let mut g = grid(&["Port Bell", "Gulu", "bell"]);
        let has = RowTest::Contains {
            text: "BELL".into(),
            match_case: false,
        };
        keep_rows(&mut g, 0, &has).unwrap();
        assert_eq!(g.ids, [0, 2]);
        let mut g = grid(&["a", "  ", ""]);
        keep_rows(&mut g, 0, &RowTest::IsEmpty).unwrap();
        assert_eq!(g.ids, [1, 2]);
    }

    #[test]
    fn flags_only_numbers_outside_the_range() {
        let g = grid(&["5", "500", "x", "", "-3"]);
        let mut flags = Vec::new();
        flag_outside(&g, 0, "0", "100", &mut flags).unwrap();
        let rows: Vec<usize> = flags.iter().map(|f| f.source_row).collect();
        assert_eq!(rows, [1, 4]);
        assert_eq!(flags[0].reason, Reason::OutsideRange);
        assert_eq!(g.cols[0][1], "500", "the value is left as it was");
        assert!(flag_outside(&g, 0, "", "", &mut flags).is_err());
    }
}
