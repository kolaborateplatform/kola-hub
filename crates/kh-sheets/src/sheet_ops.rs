//! Renaming, deleting and reordering sheets, and fixing every formula that names a sheet.
//!
//! Formulas keep their text, so a rename rewrites the sheet name inside the text, a delete turns
//! references into the sheet into `#REF!`, and a reorder needs no text change. After any of them
//! every formula is read again, because reading ties a name to a sheet number.

use crate::error::SheetsError;
use crate::history::{Edit, SheetSnap};
use crate::journal::Entry;
use crate::model::{Content, Key, compile};
use crate::refs::{Ref, Rewrite, prefix_sheet, rewrite};
use crate::workbook::Workbook;

/// What was done to the list of sheets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SheetOp {
    Rename { sheet: usize, name: String },
    Delete { sheet: usize },
    Move { from: usize, to: usize },
}

/// A sheet name as it is written in front of `!` in a formula.
fn prefix_for(name: &str) -> String {
    let plain = !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && kh_calc::parse_cell_ref(name).is_none();
    if plain {
        format!("{name}!")
    } else {
        format!("'{}'!", name.replace('\'', "''"))
    }
}

impl Workbook {
    /// Gives a sheet a new name. Formulas on every sheet that point into it follow the new name.
    pub fn rename_sheet(&mut self, sheet: usize, name: &str) -> Result<(), SheetsError> {
        self.run(Entry::RenameSheet {
            sheet,
            name: name.trim().to_string(),
        })
    }

    /// Deletes a sheet and everything on it. Formulas that read from it show `#REF!` and are never
    /// given a made-up number. The last sheet cannot be deleted.
    pub fn delete_sheet(&mut self, sheet: usize) -> Result<(), SheetsError> {
        self.run(Entry::DeleteSheet { sheet })
    }

    /// Moves a sheet so that it ends up at place `to`. Formulas keep reading the same sheets.
    pub fn move_sheet(&mut self, from: usize, to: usize) -> Result<(), SheetsError> {
        self.run(Entry::MoveSheet { from, to })
    }

    pub(crate) fn exec_sheet_op(&mut self, op: SheetOp) -> Result<(), SheetsError> {
        match &op {
            SheetOp::Rename { sheet, name } => {
                self.sheet_ok(*sheet)?;
                let taken = self
                    .sheets
                    .iter()
                    .enumerate()
                    .any(|(i, s)| i != *sheet && s.name.eq_ignore_ascii_case(name));
                if name.is_empty()
                    || name.chars().count() > crate::workbook::MAX_SHEET_NAME_CHARS
                    || taken
                {
                    return Err(SheetsError::BadSheetName);
                }
            }
            SheetOp::Delete { sheet } => {
                self.sheet_ok(*sheet)?;
                if self.sheets.len() == 1 {
                    return Err(SheetsError::LastSheet);
                }
            }
            SheetOp::Move { from, to } => {
                self.sheet_ok(*from)?;
                self.sheet_ok(*to)?;
                if from == to {
                    return Ok(());
                }
            }
        }
        let snap = self.sheet_forward(&op);
        self.history.push(Edit::SheetOp { op, snap });
        Ok(())
    }

    /// Does the change and works everything out again.
    pub(crate) fn sheet_forward(&mut self, op: &SheetOp) -> SheetSnap {
        let mut snap = SheetSnap::default();
        let names = self.names();
        let resolve = |n: &str| names.iter().position(|x| x == n);
        if !matches!(op, SheetOp::Move { .. }) {
            for (i, data) in self.sheets.iter_mut().enumerate() {
                if matches!(op, SheetOp::Delete { sheet } if *sheet == i) {
                    continue;
                }
                for (key, cell) in data.cells.iter_mut() {
                    let Content::Formula(f) = &cell.content else {
                        continue;
                    };
                    let text = rewrite_for(&f.text, op, &resolve);
                    if text == f.text {
                        continue;
                    }
                    snap.rewritten.push((i, *key, cell.clone()));
                    if let Content::Formula(f) = &mut cell.content {
                        f.text = text;
                    }
                }
            }
        }
        match op {
            SheetOp::Rename { sheet, name } => {
                let old = std::mem::replace(&mut self.sheets[*sheet].name, name.clone());
                snap.old_name = old;
            }
            SheetOp::Delete { sheet } => {
                let data = self.sheets.remove(*sheet);
                self.total -= data.cells.len().min(self.total);
                snap.removed = Some(data);
            }
            SheetOp::Move { from, to } => {
                let data = self.sheets.remove(*from);
                self.sheets.insert(*to, data);
            }
        }
        self.reread_everything();
        snap
    }

    /// Takes the change back: the layout first, then every formula it rewrote.
    pub(crate) fn sheet_backward(&mut self, op: &SheetOp, snap: SheetSnap) {
        match op {
            SheetOp::Rename { sheet, .. } => self.sheets[*sheet].name = snap.old_name,
            SheetOp::Delete { sheet } => {
                if let Some(data) = snap.removed {
                    self.total += data.cells.len();
                    self.sheets.insert(*sheet, data);
                }
            }
            SheetOp::Move { from, to } => {
                let data = self.sheets.remove(*to);
                self.sheets.insert(*from, data);
            }
        }
        for (s, key, cell) in snap.rewritten {
            self.sheets[s].cells.insert(key as Key, cell);
        }
        self.reread_everything();
    }

    fn reread_everything(&mut self) {
        self.rebuild_contexts();
        for (i, data) in self.sheets.iter_mut().enumerate() {
            let ctx = &self.contexts[i];
            for cell in data.cells.values_mut() {
                if let Content::Formula(f) = &mut cell.content {
                    f.state = compile(&f.text, ctx);
                }
            }
        }
        self.recalc_all();
    }
}

fn rewrite_for(text: &str, op: &SheetOp, resolve: &dyn Fn(&str) -> Option<usize>) -> String {
    let (target, new_name) = match op {
        SheetOp::Rename { sheet, name } => (*sheet, Some(name)),
        SheetOp::Delete { sheet } => (*sheet, None),
        SheetOp::Move { .. } => return text.to_string(),
    };
    rewrite(text, &mut |r: &Ref| {
        let Some(prefix) = &r.prefix else {
            return Rewrite::Keep;
        };
        if resolve(&prefix_sheet(prefix)) != Some(target) {
            return Rewrite::Keep;
        }
        match new_name {
            Some(name) => Rewrite::Replace(Ref {
                prefix: Some(prefix_for(name)),
                ..r.clone()
            }),
            None => Rewrite::Invalid,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::prefix_for;

    #[test]
    fn names_the_formula_reader_cannot_take_bare_are_quoted() {
        assert_eq!(prefix_for("Data_2"), "Data_2!");
        assert_eq!(prefix_for("\u{8868}"), "'\u{8868}'!");
    }
}
