//! Finding and rewriting cell references inside formula text.
//!
//! The formula tree of `kh-calc` forgets which references had a `$` and which sheet name was
//! quoted, so moving references is done on the text. Text in quotes is never touched.

use kh_calc::{MAX_COLUMNS, MAX_ROWS, column_name};

/// Most digits a row number may have before the text is not a reference.
const MAX_ROW_DIGITS: usize = 7;
/// Most letters a column may have (`XFD`).
const MAX_COLUMN_LETTERS: usize = 3;
/// What a reference to a deleted cell is written as.
pub(crate) const REF_ERROR: &str = "#REF!";

/// One end of a reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Cell {
        col: u32,
        abs_col: bool,
        row: u32,
        abs_row: bool,
    },
    Col {
        col: u32,
        abs: bool,
    },
}

/// A reference as written: an optional sheet prefix (with its `!`), one end, and maybe a second.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ref {
    pub prefix: Option<String>,
    pub a: Part,
    pub b: Option<Part>,
}

/// What to do with a reference that was found.
pub(crate) enum Rewrite {
    Keep,
    Replace(Ref),
    Invalid,
}

/// Rows or columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Axis {
    /// Insert or delete rows.
    Row,
    /// Insert or delete columns.
    Column,
}

impl Axis {
    fn limit(self) -> u32 {
        match self {
            Axis::Row => MAX_ROWS,
            Axis::Column => MAX_COLUMNS,
        }
    }
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'$') || b >= 0x80
}

fn ends_cleanly(bytes: &[u8], end: usize) -> bool {
    bytes
        .get(end)
        .is_none_or(|b| !is_ident(*b) && !matches!(b, b'(' | b'!'))
}

fn string_end(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            if bytes.get(i + 1) == Some(&b'"') {
                i += 2;
                continue;
            }
            return i + 1;
        }
        i += 1;
    }
    bytes.len()
}

/// The index of the closing quote of a sheet name that starts at `start`.
fn quoted_close(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\'' {
            if bytes.get(i + 1) == Some(&b'\'') {
                i += 2;
                continue;
            }
            return Some(i);
        }
        i += 1;
    }
    None
}

fn part_at(bytes: &[u8], at: usize) -> Option<(Part, usize)> {
    let mut i = at;
    let abs_col = bytes.get(i) == Some(&b'$');
    i += usize::from(abs_col);
    let letters_start = i;
    let mut col = 0u32;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() && i - letters_start < 4 {
        col = col * 26 + u32::from(bytes[i].to_ascii_uppercase() - b'A' + 1);
        i += 1;
    }
    let letters = i - letters_start;
    if letters == 0 || letters > MAX_COLUMN_LETTERS || col > MAX_COLUMNS {
        return None;
    }
    let col = col - 1;
    let abs_row = bytes.get(i) == Some(&b'$');
    let digits_start = i + usize::from(abs_row);
    let mut j = digits_start;
    let mut row = 0u32;
    while j < bytes.len() && bytes[j].is_ascii_digit() && j - digits_start < MAX_ROW_DIGITS {
        row = row * 10 + u32::from(bytes[j] - b'0');
        j += 1;
    }
    if j == digits_start {
        return (!abs_row).then_some((Part::Col { col, abs: abs_col }, i));
    }
    (1..=MAX_ROWS).contains(&row).then_some((
        Part::Cell {
            col,
            abs_col,
            row: row - 1,
            abs_row,
        },
        j,
    ))
}

fn same_kind(a: &Part, b: &Part) -> bool {
    matches!(
        (a, b),
        (Part::Cell { .. }, Part::Cell { .. }) | (Part::Col { .. }, Part::Col { .. })
    )
}

/// A reference starting at `at`, without any sheet prefix, and where it ends.
fn ref_at(bytes: &[u8], at: usize) -> Option<(Part, Option<Part>, usize)> {
    let (a, end_a) = part_at(bytes, at)?;
    if bytes.get(end_a) == Some(&b':')
        && let Some((b, end_b)) = part_at(bytes, end_a + 1)
        && same_kind(&a, &b)
        && ends_cleanly(bytes, end_b)
    {
        return Some((a, Some(b), end_b));
    }
    (matches!(a, Part::Cell { .. }) && ends_cleanly(bytes, end_a)).then_some((a, None, end_a))
}

fn render_part(p: &Part) -> String {
    match *p {
        Part::Cell {
            col,
            abs_col,
            row,
            abs_row,
        } => format!(
            "{}{}{}{}",
            if abs_col { "$" } else { "" },
            column_name(col),
            if abs_row { "$" } else { "" },
            row + 1
        ),
        Part::Col { col, abs } => format!("{}{}", if abs { "$" } else { "" }, column_name(col)),
    }
}

impl Ref {
    fn render(&self) -> String {
        let mut out = self.prefix.clone().unwrap_or_default();
        out.push_str(&render_part(&self.a));
        if let Some(b) = &self.b {
            out.push(':');
            out.push_str(&render_part(b));
        }
        out
    }
}

/// The lowercase sheet name inside a prefix such as `'Price list'!`.
pub(crate) fn prefix_sheet(prefix: &str) -> String {
    let name = prefix.strip_suffix('!').unwrap_or(prefix);
    match name.strip_prefix('\'').and_then(|n| n.strip_suffix('\'')) {
        Some(inner) => inner.replace("''", "'").to_lowercase(),
        None => name.to_lowercase(),
    }
}

/// Handles a reference whose text starts at `at`; returns where scanning goes on, or `None` if
/// what is there is not a reference.
fn emit(
    formula: &str,
    prefix: Option<&str>,
    at: usize,
    f: &mut dyn FnMut(&Ref) -> Rewrite,
    out: &mut String,
) -> Option<usize> {
    let (a, b, end) = ref_at(formula.as_bytes(), at)?;
    let found = Ref {
        prefix: prefix.map(str::to_string),
        a,
        b,
    };
    match f(&found) {
        Rewrite::Keep => out.push_str(&formula[at - prefix.map_or(0, str::len)..end]),
        Rewrite::Replace(new) => out.push_str(&new.render()),
        Rewrite::Invalid => out.push_str(REF_ERROR),
    }
    Some(end)
}

fn step(formula: &str, i: usize, f: &mut dyn FnMut(&Ref) -> Rewrite, out: &mut String) -> usize {
    let bytes = formula.as_bytes();
    let b = bytes[i];
    if b == b'"' {
        let end = string_end(bytes, i);
        out.push_str(&formula[i..end]);
        return end;
    }
    if b == b'\'' {
        let close = quoted_close(bytes, i).filter(|c| bytes.get(c + 1) == Some(&b'!'));
        let Some(close) = close else {
            out.push('\'');
            return i + 1;
        };
        let prefix = &formula[i..=close + 1];
        return emit(formula, Some(prefix), close + 2, f, out).unwrap_or_else(|| {
            out.push_str(prefix);
            close + 2
        });
    }
    if !is_ident(b) {
        out.push(b as char);
        return i + 1;
    }
    let mut j = i;
    while j < bytes.len() && is_ident(bytes[j]) {
        j += 1;
    }
    if bytes.get(j) == Some(&b'!') {
        let prefix = &formula[i..=j];
        return emit(formula, Some(prefix), j + 1, f, out).unwrap_or_else(|| {
            out.push_str(prefix);
            j + 1
        });
    }
    emit(formula, None, i, f, out).unwrap_or_else(|| {
        out.push_str(&formula[i..j]);
        j
    })
}

/// Rewrites every reference in `formula` (written without its `=`) through `f`.
pub(crate) fn rewrite(formula: &str, f: &mut dyn FnMut(&Ref) -> Rewrite) -> String {
    let mut out = String::with_capacity(formula.len() + 8);
    let mut i = 0;
    while i < formula.len() {
        i = step(formula, i, f, &mut out);
    }
    out
}

/// Whether `formula` holds a `#REF!` outside quotes.
pub(crate) fn has_ref_error(formula: &str) -> bool {
    if !formula.contains(REF_ERROR) {
        return false;
    }
    let mut found = false;
    let bytes = formula.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            i = string_end(bytes, i);
        } else {
            found |= formula[i..].starts_with(REF_ERROR);
            i += 1;
        }
    }
    found
}

fn shift_axis(v: u32, abs: bool, by: i64, limit: u32) -> Option<u32> {
    if abs {
        return Some(v);
    }
    let n = i64::from(v) + by;
    (0..i64::from(limit)).contains(&n).then_some(n as u32)
}

fn shift_part(p: &Part, dc: i64, dr: i64) -> Option<Part> {
    Some(match *p {
        Part::Cell {
            col,
            abs_col,
            row,
            abs_row,
        } => Part::Cell {
            col: shift_axis(col, abs_col, dc, MAX_COLUMNS)?,
            abs_col,
            row: shift_axis(row, abs_row, dr, MAX_ROWS)?,
            abs_row,
        },
        Part::Col { col, abs } => Part::Col {
            col: shift_axis(col, abs, dc, MAX_COLUMNS)?,
            abs,
        },
    })
}

/// The formula as it reads when copied `dc` columns right and `dr` rows down: relative references
/// move, `$` ones stay, and a reference that would leave the grid becomes `#REF!`.
pub(crate) fn shift_formula(formula: &str, dc: i64, dr: i64) -> String {
    if dc == 0 && dr == 0 {
        return formula.to_string();
    }
    rewrite(formula, &mut |r| {
        let a = shift_part(&r.a, dc, dr);
        let b = r.b.as_ref().map(|b| shift_part(b, dc, dr));
        match (a, b) {
            (Some(a), None) => Rewrite::Replace(Ref { a, ..r.clone() }),
            (Some(a), Some(Some(b))) => Rewrite::Replace(Ref {
                a,
                b: Some(b),
                ..r.clone()
            }),
            _ => Rewrite::Invalid,
        }
    })
}

/// A row or column block being inserted or deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shape {
    pub axis: Axis,
    pub at: u32,
    pub count: u32,
    pub insert: bool,
}

impl Shape {
    /// Where the first and last of a span of rows or columns end up, or `None` if they are gone.
    pub(crate) fn adjust(&self, lo: u32, hi: u32) -> Option<(u32, u32)> {
        let limit = self.axis.limit();
        let end = self.at.saturating_add(self.count);
        if self.insert {
            let moved = |x: u32| {
                if x >= self.at {
                    x.saturating_add(self.count)
                } else {
                    x
                }
            };
            let (nlo, nhi) = (moved(lo), moved(hi).min(limit - 1));
            return (nlo < limit).then_some((nlo, nhi));
        }
        if lo >= self.at && hi < end {
            return None;
        }
        let nlo = if lo < self.at {
            lo
        } else if lo < end {
            self.at
        } else {
            lo - self.count
        };
        let nhi = if hi < self.at {
            hi
        } else if hi < end {
            self.at.saturating_sub(1)
        } else {
            hi - self.count
        };
        Some((nlo, nhi))
    }
}

fn coord(p: &Part, axis: Axis) -> Option<u32> {
    match (p, axis) {
        (Part::Cell { col, .. }, Axis::Column) | (Part::Col { col, .. }, Axis::Column) => {
            Some(*col)
        }
        (Part::Cell { row, .. }, Axis::Row) => Some(*row),
        (Part::Col { .. }, Axis::Row) => None,
    }
}

fn with_coord(p: &Part, axis: Axis, v: u32) -> Part {
    match (*p, axis) {
        (
            Part::Cell {
                abs_col,
                row,
                abs_row,
                ..
            },
            Axis::Column,
        ) => Part::Cell {
            col: v,
            abs_col,
            row,
            abs_row,
        },
        (Part::Col { abs, .. }, Axis::Column) => Part::Col { col: v, abs },
        (
            Part::Cell {
                col,
                abs_col,
                abs_row,
                ..
            },
            Axis::Row,
        ) => Part::Cell {
            col,
            abs_col,
            row: v,
            abs_row,
        },
        (part, Axis::Row) => part,
    }
}

fn adjust_ref(r: &Ref, shape: &Shape) -> Rewrite {
    let end = r.b.as_ref().unwrap_or(&r.a);
    let (Some(ca), Some(cb)) = (coord(&r.a, shape.axis), coord(end, shape.axis)) else {
        return Rewrite::Keep;
    };
    let Some((nlo, nhi)) = shape.adjust(ca.min(cb), ca.max(cb)) else {
        return Rewrite::Invalid;
    };
    let (na, nb) = if ca <= cb { (nlo, nhi) } else { (nhi, nlo) };
    if (na, nb) == (ca, cb) {
        return Rewrite::Keep;
    }
    Rewrite::Replace(Ref {
        prefix: r.prefix.clone(),
        a: with_coord(&r.a, shape.axis, na),
        b: r.b.as_ref().map(|b| with_coord(b, shape.axis, nb)),
    })
}

/// The formula after `shape` happened on sheet `target`. `host` is the sheet the formula lives
/// on, and `resolve` turns a lowercase sheet name into its number.
pub(crate) fn adjust_formula(
    formula: &str,
    host: usize,
    target: usize,
    shape: &Shape,
    resolve: &dyn Fn(&str) -> Option<usize>,
) -> String {
    rewrite(formula, &mut |r| {
        let sheet = match &r.prefix {
            None => Some(host),
            Some(p) => resolve(&prefix_sheet(p)),
        };
        if sheet == Some(target) {
            adjust_ref(r, shape)
        } else {
            Rewrite::Keep
        }
    })
}
