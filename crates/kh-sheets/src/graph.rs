//! Who reads whom, so an edit recalculates only the cells it can change.

use kh_calc::{CellRef, Expr, MAX_COLUMNS};

use crate::fx::FxMap;

/// A cell anywhere in the workbook: the sheet's column offset plus the column, then the row.
pub(crate) type GKey = (u32, u32);

/// Ranges wider than this are kept in one short list instead of one entry per column.
const MAX_INDEXED_COLUMNS: u32 = 64;

pub(crate) fn gkey(sheet: usize, col: u32, row: u32) -> GKey {
    (sheet as u32 * MAX_COLUMNS + col, row)
}

pub(crate) fn split(g: GKey) -> (usize, u32, u32) {
    ((g.0 / MAX_COLUMNS) as usize, g.0 % MAX_COLUMNS, g.1)
}

type Span = (u32, u32, GKey);

#[derive(Default)]
pub(crate) struct Graph {
    singles: FxMap<GKey, Vec<GKey>>,
    by_column: FxMap<u32, Vec<Span>>,
    wide: Vec<(u32, u32, u32, u32, GKey)>,
    /// Edges added since the last rebuild. Edges of replaced formulas stay until then; they only
    /// cause a cell to be worked out once more than needed.
    pub(crate) added: usize,
}

fn corners(a: &CellRef, b: &CellRef) -> (u32, u32, u32, u32) {
    (
        a.col.min(b.col),
        a.row.min(b.row),
        a.col.max(b.col),
        a.row.max(b.row),
    )
}

impl Graph {
    pub(crate) fn clear(&mut self) {
        *self = Graph::default();
    }

    pub(crate) fn add(&mut self, dependant: GKey, e: &Expr) {
        match e {
            Expr::Ref(r) => {
                self.singles
                    .entry((r.col, r.row))
                    .or_default()
                    .push(dependant);
                self.added += 1;
            }
            Expr::Range(a, b) => self.add_range(dependant, corners(a, b)),
            Expr::Neg(x) | Expr::Percent(x) => self.add(dependant, x),
            Expr::Binary(_, x, y) | Expr::Compare(_, x, y) => {
                self.add(dependant, x);
                self.add(dependant, y);
            }
            Expr::Call(_, args) => args.iter().for_each(|a| self.add(dependant, a)),
            Expr::Num(_) | Expr::Text(_) | Expr::Bool(_) | Expr::Var(_) => {}
        }
    }

    fn add_range(&mut self, dep: GKey, (c0, r0, c1, r1): (u32, u32, u32, u32)) {
        self.added += 1;
        if c1 - c0 >= MAX_INDEXED_COLUMNS {
            self.wide.push((c0, r0, c1, r1, dep));
            return;
        }
        for c in c0..=c1 {
            self.by_column.entry(c).or_default().push((r0, r1, dep));
        }
    }

    /// The formulas that read `at`, each once.
    pub(crate) fn dependants(&self, at: GKey) -> Vec<GKey> {
        let mut out = self.singles.get(&at).cloned().unwrap_or_default();
        if let Some(list) = self.by_column.get(&at.0) {
            out.extend(
                list.iter()
                    .filter(|(r0, r1, _)| (*r0..=*r1).contains(&at.1))
                    .map(|e| e.2),
            );
        }
        out.extend(
            self.wide
                .iter()
                .filter(|(c0, r0, c1, r1, _)| {
                    (*c0..=*c1).contains(&at.0) && (*r0..=*r1).contains(&at.1)
                })
                .map(|e| e.4),
        );
        out.sort_unstable();
        out.dedup();
        out
    }
}
