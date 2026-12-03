//! Find and replace, and sorting the rows of a selection. Each is one undoable, journaled edit.

use std::cmp::Ordering;

use kh_calc::{Expr, MAX_COLUMNS, Value, parse_formula_in};
use serde::{Deserialize, Serialize};

use crate::error::SheetsError;
use crate::journal::Entry;
use crate::model::{Cell, Content, Key, Range, State, compile};
use crate::refs::shift_formula;
use crate::workbook::{Workbook, check_text, typed_value};

/// A literal as the person would type it, or `None` for an empty cell or an error value.
fn value_input(v: &Value) -> Option<String> {
    match v {
        Value::Empty | Value::Err(_) => None,
        other => Some(other.to_string()),
    }
}

/// Longest text that can be searched for.
const MAX_FIND_CHARS: usize = 255;

/// Functions whose answer does not depend on the order of the rows they read.
const ORDER_FREE: &[&str] = &[
    "SUM", "AVERAGE", "COUNT", "COUNTA", "MIN", "MAX", "PRODUCT", "MEDIAN", "COUNTIF",
];

/// Most columns one sort may use.
pub const MAX_SORT_KEYS: usize = 5;

/// One column to sort by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortKey {
    /// The column.
    pub col: u32,
    /// Largest or last first.
    pub descending: bool,
}

/// What a find and replace did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceReport {
    /// Cells that changed.
    pub replaced: usize,
    /// Formulas left alone because the new text would not be a formula the engine can calculate.
    pub skipped: usize,
}

/// How to look for text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindOptions {
    /// Capital and small letters count as different.
    pub match_case: bool,
    /// The whole cell must be the text, not just contain it.
    pub whole_cell: bool,
    /// Look inside formulas too. Otherwise formulas are never touched.
    pub formulas: bool,
}

fn same_char(a: char, b: char, match_case: bool) -> bool {
    a == b || (!match_case && a.to_lowercase().eq(b.to_lowercase()))
}

/// `text` with every non-overlapping `find` replaced, or `None` if it does not occur.
fn replace_text(text: &str, find: &[char], with: &str, opts: &FindOptions) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let at = |i: usize| {
        chars.len() >= i + find.len()
            && find
                .iter()
                .enumerate()
                .all(|(k, f)| same_char(chars[i + k], *f, opts.match_case))
    };
    if opts.whole_cell {
        return (chars.len() == find.len() && at(0)).then(|| with.to_string());
    }
    let (mut out, mut i, mut hit) = (String::new(), 0, false);
    while i < chars.len() {
        if at(i) {
            out.push_str(with);
            i += find.len();
            hit = true;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    hit.then_some(out)
}

/// A reference found in a formula: columns (with the sheet's offset), rows, and whether the
/// function around it ignores the order of the rows.
struct Hit {
    c0: u32,
    r0: u32,
    c1: u32,
    r1: u32,
    is_range: bool,
    order_free: bool,
}

fn hits(e: &Expr, order_free: bool, out: &mut Vec<Hit>) {
    match e {
        Expr::Ref(r) => out.push(Hit {
            c0: r.col,
            r0: r.row,
            c1: r.col,
            r1: r.row,
            is_range: false,
            order_free,
        }),
        Expr::Range(a, b) => out.push(Hit {
            c0: a.col.min(b.col),
            r0: a.row.min(b.row),
            c1: a.col.max(b.col),
            r1: a.row.max(b.row),
            is_range: true,
            order_free,
        }),
        Expr::Neg(x) | Expr::Percent(x) => hits(x, false, out),
        Expr::Binary(_, x, y) | Expr::Compare(_, x, y) => {
            hits(x, false, out);
            hits(y, false, out);
        }
        Expr::Call(name, args) => {
            let free = ORDER_FREE.contains(&name.as_str());
            args.iter().for_each(|a| hits(a, free, out));
        }
        _ => {}
    }
}

/// Order of two values in a sort: numbers, text, truth values, errors; blanks always last.
fn sort_order(a: &Value, b: &Value, descending: bool) -> Ordering {
    let class = |v: &Value| match v {
        Value::Num(_) => 0,
        Value::Text(t) if !t.is_empty() => 1,
        Value::Bool(_) => 2,
        Value::Err(_) => 3,
        _ => 4,
    };
    let (ca, cb) = (class(a), class(b));
    if ca == 4 || cb == 4 {
        return ca.cmp(&cb);
    }
    let within = match (a, b) {
        (Value::Num(x), Value::Num(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (Value::Text(x), Value::Text(y)) => x.to_lowercase().cmp(&y.to_lowercase()),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        _ => Ordering::Equal,
    };
    let natural = ca.cmp(&cb).then(within);
    if descending {
        natural.reverse()
    } else {
        natural
    }
}

impl Workbook {
    /// Replaces `find` with `with` in the text of cells, in `range` or the whole sheet. Numbers
    /// and plain text are searched as they are typed; formulas only when `opts.formulas` is set.
    pub fn replace_all(
        &mut self,
        sheet: usize,
        range: Option<Range>,
        find: &str,
        with: &str,
        opts: FindOptions,
    ) -> Result<ReplaceReport, SheetsError> {
        let entry = Entry::Replace {
            sheet,
            range,
            find: find.to_string(),
            with: with.to_string(),
            opts,
        };
        let report = self.exec_replace_entry(&entry)?;
        if !self.replaying {
            self.pending.push(entry);
        }
        Ok(report)
    }

    pub(crate) fn exec_replace_entry(&mut self, e: &Entry) -> Result<ReplaceReport, SheetsError> {
        let Entry::Replace {
            sheet,
            range,
            find,
            with,
            opts,
        } = e
        else {
            return Ok(ReplaceReport {
                replaced: 0,
                skipped: 0,
            });
        };
        self.exec_replace(*sheet, *range, find, with, opts)
    }

    fn exec_replace(
        &mut self,
        sheet: usize,
        range: Option<Range>,
        find: &str,
        with: &str,
        opts: &FindOptions,
    ) -> Result<ReplaceReport, SheetsError> {
        self.sheet_ok(sheet)?;
        let needle: Vec<char> = find.chars().collect();
        if needle.is_empty() || needle.len() > MAX_FIND_CHARS {
            return Err(SheetsError::BadSearch);
        }
        check_text(with)?;
        let keys = match range {
            Some(r) => self.keys_in(sheet, &self.checked_range(sheet, r)?),
            None => {
                let mut k: Vec<Key> = self.sheets[sheet].cells.keys().copied().collect();
                k.sort_unstable_by_key(|k| (k.1, k.0));
                k
            }
        };
        let (mut edits, mut skipped) = (Vec::new(), 0);
        for key in keys {
            let cell = &self.sheets[sheet].cells[&key];
            match &cell.content {
                Content::Formula(f) if opts.formulas => {
                    let Some(text) = replace_text(&f.text, &needle, with, opts) else {
                        continue;
                    };
                    check_text(&text)?;
                    let state = compile(&text, self.context(sheet));
                    let was_ready = matches!(f.state, State::Ready(_));
                    if !(was_ready && matches!(state, State::Ready(_))) {
                        skipped += 1;
                        continue;
                    }
                    let mut next = Cell::formula(text, state, None);
                    next.format = cell.format.clone();
                    edits.push((sheet, key, Some(next)));
                }
                Content::Formula(_) => {}
                Content::Literal => {
                    let Some(input) = value_input(&cell.value) else {
                        continue;
                    };
                    let Some(text) = replace_text(&input, &needle, with, opts) else {
                        continue;
                    };
                    check_text(&text)?;
                    // Text stays text: a result such as "=1+1" must not turn into a formula.
                    let value = match cell.value {
                        Value::Text(_) => Value::Text(text),
                        _ => typed_value(&text),
                    };
                    let mut next = Cell::literal(value);
                    next.format = cell.format.clone();
                    edits.push((sheet, key, Some(next)));
                }
            }
        }
        let replaced = edits.len();
        self.apply(edits)?;
        Ok(ReplaceReport { replaced, skipped })
    }

    /// Sorts the rows of `range` by the values in column `by`. A header row stays on top when
    /// `header` is set. Refused, with nothing changed, when a formula would mean something else
    /// afterwards.
    pub fn sort_rows(
        &mut self,
        sheet: usize,
        range: Range,
        by: u32,
        descending: bool,
        header: bool,
    ) -> Result<(), SheetsError> {
        let keys = [SortKey {
            col: by,
            descending,
        }];
        self.sort_rows_by(sheet, range, &keys, header)
    }

    /// Sorts the rows of `range` by several columns: the first decides, the next ones break ties.
    /// Rows that tie on every column keep their order. Otherwise like [`Workbook::sort_rows`].
    pub fn sort_rows_by(
        &mut self,
        sheet: usize,
        range: Range,
        keys: &[SortKey],
        header: bool,
    ) -> Result<(), SheetsError> {
        self.run(Entry::SortBy {
            sheet,
            range,
            keys: keys.to_vec(),
            header,
        })
    }

    pub(crate) fn exec_sort(
        &mut self,
        sheet: usize,
        range: Range,
        keys: &[SortKey],
        header: bool,
    ) -> Result<(), SheetsError> {
        let r = self.checked_range(sheet, range)?;
        let first = r.row0 + u32::from(header);
        let bad_key = keys.iter().any(|k| k.col < r.col0 || k.col > r.col1);
        if keys.is_empty() || keys.len() > MAX_SORT_KEYS || bad_key || first >= r.row1 {
            return Err(SheetsError::BadSortRange);
        }
        let rect = Range { row0: first, ..r };
        self.check_sort_is_safe(sheet, rect)?;
        let cells = &self.sheets[sheet].cells;
        let mut order: Vec<u32> = (rect.row0..=rect.row1).collect();
        let key_of = |col: u32, row: u32| {
            cells
                .get(&(col, row))
                .map_or(Value::Empty, |c| c.value.clone())
        };
        order.sort_by(|a, b| {
            keys.iter()
                .map(|k| sort_order(&key_of(k.col, *a), &key_of(k.col, *b), k.descending))
                .find(|o| o.is_ne())
                .unwrap_or(Ordering::Equal)
        });
        let mut edits = Vec::new();
        for (i, src) in order.iter().enumerate() {
            let dst = rect.row0 + i as u32;
            if *src == dst {
                continue;
            }
            for col in rect.col0..=rect.col1 {
                let from = self.sheets[sheet].cells.get(&(col, *src));
                let to = self.sheets[sheet].cells.get(&(col, dst));
                if from.is_none() && to.is_none() {
                    continue;
                }
                let moved =
                    from.map(|c| self.moved_cell(sheet, c, i64::from(dst) - i64::from(*src)));
                edits.push((sheet, (col, dst), moved));
            }
        }
        self.apply(edits)
    }

    /// A cell moved `dr` rows down. A formula keeps meaning the same cells of its own row.
    fn moved_cell(&self, sheet: usize, cell: &Cell, dr: i64) -> Cell {
        let Content::Formula(f) = &cell.content else {
            return cell.clone();
        };
        let text = shift_formula(&f.text, 0, dr);
        let state = compile(&text, self.context(sheet));
        let mut next = Cell::formula(text, state, None);
        next.format = cell.format.clone();
        next
    }

    /// Refuses a sort of `rect` (the rows that move) when any formula would silently mean
    /// something else afterwards.
    fn check_sort_is_safe(&self, sheet: usize, rect: Range) -> Result<(), SheetsError> {
        let base = sheet as u32 * MAX_COLUMNS;
        let inside = |c: u32, r: u32| {
            (rect.col0..=rect.col1).contains(&c) && (rect.row0..=rect.row1).contains(&r)
        };
        for (s, data) in self.sheets.iter().enumerate() {
            for (&(col, row), cell) in &data.cells {
                let Content::Formula(f) = &cell.content else {
                    continue;
                };
                let moves = s == sheet && inside(col, row);
                let expr = match &f.state {
                    State::Ready(e) => e.clone(),
                    State::RefError if !moves => continue,
                    // Cannot be moved without losing the value the file saved for it.
                    _ if moves => return Err(SheetsError::SortChangesFormulas),
                    _ => parse_formula_in(&f.text, self.context(s))
                        .map_err(|_| SheetsError::SortChangesFormulas)?,
                };
                let mut found = Vec::new();
                hits(&expr, false, &mut found);
                if moves {
                    self.check_moving_formula(sheet, row, f, rect, &found)?;
                    continue;
                }
                for h in &found {
                    let on_sheet = h.c0 >= base && h.c1 < base + MAX_COLUMNS;
                    let touches = on_sheet
                        && h.c1 - base >= rect.col0
                        && h.c0 - base <= rect.col1
                        && h.r1 >= rect.row0
                        && h.r0 <= rect.row1;
                    let covers_rows = h.r0 <= rect.row0 && h.r1 >= rect.row1;
                    if touches && !(h.is_range && h.order_free && covers_rows) {
                        return Err(SheetsError::SortChangesFormulas);
                    }
                }
            }
        }
        Ok(())
    }

    /// A formula in a moving row may only read cells of its own row inside the sorted columns,
    /// written so that they move with it.
    fn check_moving_formula(
        &self,
        sheet: usize,
        row: u32,
        f: &crate::model::Formula,
        rect: Range,
        found: &[Hit],
    ) -> Result<(), SheetsError> {
        let base = sheet as u32 * MAX_COLUMNS;
        let own_row = |h: &Hit| {
            h.r0 == row && h.r1 == row && h.c0 >= base + rect.col0 && h.c1 <= base + rect.col1
        };
        if !found.iter().all(own_row) {
            return Err(SheetsError::SortChangesFormulas);
        }
        // A reference fixed with a dollar sign would stay behind when the row moves.
        let down = shift_formula(&f.text, 0, 1);
        let State::Ready(shifted) = compile(&down, self.context(sheet)) else {
            return Err(SheetsError::SortChangesFormulas);
        };
        let mut after = Vec::new();
        hits(&shifted, false, &mut after);
        let moved_ok = after.iter().all(|h| h.r0 == row + 1 && h.r1 == row + 1);
        if moved_ok {
            Ok(())
        } else {
            Err(SheetsError::SortChangesFormulas)
        }
    }
}
