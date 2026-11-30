//! Steps that change which columns there are: split, join, remove and move.

use crate::apply::{Flag, Grid, StepError};
use crate::edit::MAX_CELL_BYTES;
use crate::steps::MAX_SPLIT_PARTS;

/// The pieces of one cell. There are always `parts` of them, padded with empty text, and anything
/// left over stays in the last one. Spaces around each piece are removed.
pub(crate) fn split_cell(cell: &str, separator: &str, parts: usize) -> Vec<String> {
    let parts = parts.clamp(1, MAX_SPLIT_PARTS);
    let mut pieces: Vec<String> = cell
        .splitn(parts, separator)
        .map(|p| p.trim().to_owned())
        .collect();
    pieces.resize(parts, String::new());
    pieces
}

fn check_new_name(grid: &Grid, name: &str) -> Result<(), StepError> {
    if grid.names.iter().any(|n| n == name) {
        return Err(StepError::DuplicateName(name.to_owned()));
    }
    Ok(())
}

pub(crate) fn split(
    grid: &mut Grid,
    col: usize,
    separator: &str,
    parts: usize,
) -> Result<(), StepError> {
    if separator.is_empty() || !(2..=MAX_SPLIT_PARTS).contains(&parts) {
        return Err(StepError::Invalid("this split is not valid".into()));
    }
    let base = grid.names[col].clone();
    let names: Vec<String> = (1..=parts).map(|i| format!("{base} {i}")).collect();
    for n in &names {
        check_new_name(grid, n)?;
    }
    let mut new_cols: Vec<Vec<String>> = (0..parts)
        .map(|_| Vec::with_capacity(grid.ids.len()))
        .collect();
    for cell in &grid.cols[col] {
        for (piece, out) in split_cell(cell, separator, parts)
            .into_iter()
            .zip(&mut new_cols)
        {
            out.push(piece);
        }
    }
    for (offset, (name, cells)) in names.into_iter().zip(new_cols).enumerate() {
        grid.names.insert(col + 1 + offset, name);
        grid.cols.insert(col + 1 + offset, cells);
    }
    Ok(())
}

pub(crate) fn join(
    grid: &mut Grid,
    cols: &[usize],
    separator: &str,
    name: &str,
) -> Result<(), StepError> {
    check_new_name(grid, name)?;
    let mut joined: Vec<String> = Vec::with_capacity(grid.ids.len());
    for row in 0..grid.ids.len() {
        let mut text = String::new();
        for &c in cols {
            let cell = grid.cols[c][row].trim();
            if cell.is_empty() {
                continue;
            }
            if !text.is_empty() {
                text.push_str(separator);
            }
            text.push_str(cell);
            if text.len() > MAX_CELL_BYTES {
                return Err(StepError::Invalid("a joined cell would be too long".into()));
            }
        }
        joined.push(text);
    }
    // Beside the last column joined, so the new one is next to what it was made from.
    let at = cols
        .iter()
        .copied()
        .max()
        .map_or(grid.cols.len(), |m| m + 1);
    grid.names.insert(at, name.to_owned());
    grid.cols.insert(at, joined);
    Ok(())
}

pub(crate) fn remove(grid: &mut Grid, col: usize, flags: &mut Vec<Flag>) -> Result<(), StepError> {
    if grid.cols.len() == 1 {
        return Err(StepError::Invalid(
            "a table needs at least one column".into(),
        ));
    }
    let name = grid.names.remove(col);
    grid.cols.remove(col);
    flags.retain(|f| f.column != name);
    Ok(())
}

/// Moves a column before the column at `before`, or to the end.
pub(crate) fn move_column(
    grid: &mut Grid,
    col: usize,
    before: Option<usize>,
) -> Result<(), StepError> {
    if before == Some(col) {
        return Err(StepError::Invalid(
            "a column cannot be moved before itself".into(),
        ));
    }
    let name = grid.names.remove(col);
    let cells = grid.cols.remove(col);
    let at = match before {
        Some(b) if b > col => b - 1,
        Some(b) => b,
        None => grid.cols.len(),
    };
    grid.names.insert(at, name);
    grid.cols.insert(at, cells);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> Grid {
        Grid {
            names: vec!["a".into(), "b".into(), "c".into()],
            cols: vec![
                vec!["x, y, z".into(), "p".into()],
                vec!["1".into(), "".into()],
                vec!["2".into(), "3".into()],
            ],
            ids: vec![0, 1],
        }
    }

    #[test]
    fn splits_into_a_fixed_number_of_columns_beside_the_original() {
        let mut g = grid();
        split(&mut g, 0, ",", 2).unwrap();
        assert_eq!(g.names, ["a", "a 1", "a 2", "b", "c"]);
        assert_eq!(g.cols[1], ["x", "p"]);
        assert_eq!(
            g.cols[2],
            ["y, z", ""],
            "left over text stays in the last piece"
        );
        assert!(split(&mut g, 3, ",", 2).is_ok());
        assert!(matches!(
            split(&mut g, 0, ",", 2),
            Err(StepError::DuplicateName(_))
        ));
        assert!(split(&mut grid(), 0, "", 2).is_err());
        assert!(split(&mut grid(), 0, ",", MAX_SPLIT_PARTS + 1).is_err());
    }

    #[test]
    fn splitting_text_without_the_separator_keeps_it_in_the_first_piece() {
        assert_eq!(split_cell("abc", "|", 3), ["abc", "", ""]);
        assert_eq!(split_cell("", "|", 2), ["", ""]);
    }

    #[test]
    fn joins_leaving_out_empty_cells() {
        let mut g = grid();
        join(&mut g, &[0, 1], " ", "ab").unwrap();
        assert_eq!(g.names, ["a", "b", "ab", "c"]);
        assert_eq!(g.cols[2], ["x, y, z 1", "p"]);
        assert!(matches!(
            join(&mut g, &[0, 1], " ", "c"),
            Err(StepError::DuplicateName(_))
        ));
    }

    #[test]
    fn removes_and_moves_columns() {
        let mut g = grid();
        let mut flags = vec![Flag {
            source_row: 0,
            column: "b".into(),
            value: "1".into(),
            reason: crate::apply::Reason::UnreadableNumber,
        }];
        remove(&mut g, 1, &mut flags).unwrap();
        assert_eq!(g.names, ["a", "c"]);
        assert!(flags.is_empty());
        assert!(
            remove(
                &mut Grid {
                    names: vec!["a".into()],
                    cols: vec![vec![]],
                    ids: vec![]
                },
                0,
                &mut flags
            )
            .is_err()
        );
        let mut g = grid();
        move_column(&mut g, 0, None).unwrap();
        assert_eq!(g.names, ["b", "c", "a"]);
        move_column(&mut g, 2, Some(1)).unwrap();
        assert_eq!(g.names, ["b", "a", "c"]);
        assert!(move_column(&mut g, 1, Some(1)).is_err());
    }
}
