//! Steps that change the text of one column: find and replace, fill empty cells, change case.

use std::collections::HashSet;

use crate::apply::{Flag, Grid, StepError};
use crate::steps::CaseStyle;

/// Longest cell a step may make, the same as the longest cell the readers open.
pub(crate) const MAX_CELL_BYTES: usize = 1 << 20;
/// Most text one step may add to a column. Without it a long value in many cells uses up the memory
/// before the size of the table is checked.
const MAX_ADDED_BYTES: usize = 192 << 20;

fn spend(left: &mut usize, bytes: usize) -> Result<(), StepError> {
    *left = left
        .checked_sub(bytes)
        .ok_or_else(|| StepError::Invalid("this would make the table too large".into()))?;
    Ok(())
}

/// Where the next match of `needle` starts at or after `from`, and how long it is in `hay`.
/// With `match_case` off, letters match whatever their capitals.
fn find_from(hay: &str, needle: &[char], from: usize, match_case: bool) -> Option<(usize, usize)> {
    for (offset, _) in hay[from..].char_indices() {
        let start = from + offset;
        if let Some(len) = match_len(&hay[start..], needle, match_case) {
            return Some((start, len));
        }
    }
    None
}

/// The length in `rest` of a match of `needle` at its start. A match must end between two letters.
fn match_len(rest: &str, needle: &[char], match_case: bool) -> Option<usize> {
    let mut k = 0;
    for (at, ch) in rest.char_indices() {
        if match_case {
            if needle.get(k) != Some(&ch) {
                return None;
            }
            k += 1;
        } else {
            for lower in ch.to_lowercase() {
                if needle.get(k) != Some(&lower) {
                    return None;
                }
                k += 1;
            }
        }
        if k == needle.len() {
            return Some(at + ch.len_utf8());
        }
    }
    None
}

/// The cell with every match replaced, or `None` when nothing matched or the result would be too long.
pub(crate) fn replace_text(
    cell: &str,
    find: &str,
    replace: &str,
    match_case: bool,
) -> Option<String> {
    let needle: Vec<char> = if match_case {
        find.chars().collect()
    } else {
        find.chars().flat_map(char::to_lowercase).collect()
    };
    if needle.is_empty() {
        return None;
    }
    let mut out = String::new();
    let (mut at, mut changed) = (0, false);
    while let Some((start, len)) = find_from(cell, &needle, at, match_case) {
        out.push_str(&cell[at..start]);
        out.push_str(replace);
        at = start + len;
        changed = true;
        if out.len() > MAX_CELL_BYTES {
            return None;
        }
    }
    if !changed {
        return None;
    }
    out.push_str(&cell[at..]);
    (out.len() <= MAX_CELL_BYTES).then_some(out)
}

pub(crate) fn find_replace(
    grid: &mut Grid,
    col: usize,
    find: &str,
    replace: &str,
    match_case: bool,
) -> Result<(), StepError> {
    let mut left = MAX_ADDED_BYTES;
    for cell in &mut grid.cols[col] {
        if let Some(new) = replace_text(cell, find, replace, match_case) {
            spend(&mut left, new.len().saturating_sub(cell.len()))?;
            *cell = new;
        }
    }
    Ok(())
}

/// Puts `value` in empty cells. A cell that an earlier step flagged and this one filled is no longer flagged.
pub(crate) fn fill_empty(
    grid: &mut Grid,
    col: usize,
    value: &str,
    flags: &mut Vec<Flag>,
) -> Result<(), StepError> {
    let mut left = MAX_ADDED_BYTES;
    let mut filled: HashSet<usize> = HashSet::new();
    for (row, cell) in grid.cols[col].iter_mut().enumerate() {
        if cell.trim().is_empty() && cell != value {
            spend(&mut left, value.len())?;
            value.clone_into(cell);
            filled.insert(grid.ids[row]);
        }
    }
    if !filled.is_empty() {
        let name = &grid.names[col];
        flags.retain(|f| !(f.column == *name && filled.contains(&f.source_row)));
    }
    Ok(())
}

fn title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word_start = true;
    for ch in text.chars() {
        if ch.is_alphanumeric() || ch == '\'' {
            if word_start {
                out.extend(ch.to_uppercase());
            } else {
                out.extend(ch.to_lowercase());
            }
            word_start = false;
        } else {
            out.push(ch);
            word_start = true;
        }
    }
    out
}

pub(crate) fn change_case(grid: &mut Grid, col: usize, style: CaseStyle) {
    for cell in &mut grid.cols[col] {
        let new = match style {
            CaseStyle::Upper => cell.to_uppercase(),
            CaseStyle::Lower => cell.to_lowercase(),
            CaseStyle::Title => title_case(cell),
        };
        if new != *cell && new.len() <= MAX_CELL_BYTES {
            *cell = new;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_plain_text_everywhere() {
        assert_eq!(replace_text("a-b-c", "-", " ", true).unwrap(), "a b c");
        assert_eq!(
            replace_text("Kla Kla", "kla", "Lira", false).unwrap(),
            "Lira Lira"
        );
        assert_eq!(replace_text("Kla", "kla", "K", true), None);
        assert_eq!(replace_text("x.y", ".", "", true).unwrap(), "xy");
        assert_eq!(
            replace_text("a.b", "(.*)", "z", true),
            None,
            "no patterns: text is taken as it is"
        );
        assert_eq!(replace_text("été", "É", "e", false).unwrap(), "ete");
    }

    #[test]
    fn a_replacement_that_would_be_too_long_leaves_the_cell() {
        let cell = "a".repeat(MAX_CELL_BYTES - 10);
        assert_eq!(replace_text(&cell, "a", "bb", true), None);
    }

    #[test]
    fn fills_only_empty_cells_and_settles_their_flags() {
        let mut g = Grid {
            names: vec!["n".into()],
            cols: vec![vec!["1".into(), " ".into(), "".into()]],
            ids: vec![0, 1, 2],
        };
        let mut flags = vec![Flag {
            source_row: 2,
            column: "n".into(),
            value: String::new(),
            reason: crate::apply::Reason::EmptyNumber,
        }];
        fill_empty(&mut g, 0, "0", &mut flags).unwrap();
        assert_eq!(g.cols[0], ["1", "0", "0"]);
        assert!(flags.is_empty());
    }

    #[test]
    fn a_step_that_would_fill_the_memory_stops() {
        let rows = MAX_ADDED_BYTES / MAX_CELL_BYTES + 2;
        let mut g = Grid {
            names: vec!["n".into()],
            cols: vec![vec![String::new(); rows]],
            ids: (0..rows).collect(),
        };
        let long = "x".repeat(MAX_CELL_BYTES);
        assert!(fill_empty(&mut g, 0, &long, &mut Vec::new()).is_err());
    }

    #[test]
    fn changes_case() {
        let mut g = Grid {
            names: vec!["n".into()],
            cols: vec![vec!["o'brien mc-kay".into(), "ÉCOLE".into()]],
            ids: vec![0, 1],
        };
        change_case(&mut g, 0, CaseStyle::Title);
        assert_eq!(g.cols[0], ["O'brien Mc-Kay", "École"]);
        change_case(&mut g, 0, CaseStyle::Upper);
        assert_eq!(g.cols[0][1], "ÉCOLE");
        change_case(&mut g, 0, CaseStyle::Lower);
        assert_eq!(g.cols[0][1], "école");
    }
}
