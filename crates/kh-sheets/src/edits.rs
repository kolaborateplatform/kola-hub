//! Editing: typing, paste, clear, fill, formats and layout.

use kh_calc::{CalcError, MAX_COLUMNS, MAX_ROWS, Value};
use serde::{Deserialize, Serialize};

use crate::error::{MAX_FILLED_CELLS, SheetsError};
use crate::format::clean;
use crate::graph::gkey;
use crate::history::{Change, Edit};
use crate::journal::Entry;
use crate::model::{Cell, Content, Formula, Key, NumberFormat, Range};
use crate::refs::shift_formula;
use crate::workbook::{Workbook, arc_format, check_cell, check_text, typed_value};

/// Most rows that can be frozen.
pub(crate) const MAX_FROZEN_ROWS: u32 = 1_000;
/// Widest a column may be, in characters.
pub(crate) const MAX_COLUMN_WIDTH: f32 = 255.0;

/// What one copied cell holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum BlockValue {
    /// Nothing.
    Empty,
    /// A number.
    Number(f64),
    /// Text, kept as text even if it looks like a number.
    Text(String),
    /// A truth value.
    Bool(bool),
    /// An error such as `#DIV/0!`.
    Error(String),
    /// A formula, with its `=`.
    Formula(String),
}

/// One copied cell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockCell {
    /// The content.
    pub value: BlockValue,
    /// The number format, if it has one.
    pub format: Option<NumberFormat>,
}

/// Cells taken from the grid or from text on the clipboard, ready to paste.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    /// Where the top left cell was copied from, so pasted formulas move their references. `None`
    /// for text that came from outside.
    pub origin: Option<(u32, u32)>,
    /// The cells, row by row.
    pub rows: Vec<Vec<BlockCell>>,
}

/// An error value read back from its spelling.
pub(crate) fn error_value(text: &str) -> Value {
    match text {
        "#DIV/0!" => Value::Err(CalcError::Div0),
        "#VALUE!" => Value::Err(CalcError::Value),
        "#REF!" => Value::Err(CalcError::Ref),
        "#NAME?" => Value::Err(CalcError::Name),
        "#NUM!" => Value::Err(CalcError::Num),
        "#N/A" => Value::Err(CalcError::Na),
        _ => Value::Text(text.to_string()),
    }
}

fn block_value(cell: &Cell) -> BlockValue {
    if let Content::Formula(f) = &cell.content {
        return BlockValue::Formula(format!("={}", f.text));
    }
    match &cell.value {
        Value::Empty => BlockValue::Empty,
        Value::Num(n) => BlockValue::Number(*n),
        Value::Text(t) => BlockValue::Text(t.clone()),
        Value::Bool(b) => BlockValue::Bool(*b),
        Value::Err(e) => BlockValue::Error(e.to_string()),
    }
}

fn area(r: &Range) -> u64 {
    u64::from(r.col1 - r.col0 + 1) * u64::from(r.row1 - r.row0 + 1)
}

impl Workbook {
    /// Types `input` into a cell. Starting with `=` it is a formula.
    pub fn set_cell(
        &mut self,
        sheet: usize,
        col: u32,
        row: u32,
        input: &str,
    ) -> Result<(), SheetsError> {
        self.run(Entry::SetCell {
            sheet,
            col,
            row,
            input: input.to_string(),
        })
    }

    pub(crate) fn exec_set_cell(
        &mut self,
        sheet: usize,
        col: u32,
        row: u32,
        input: &str,
    ) -> Result<(), SheetsError> {
        self.sheet_ok(sheet)?;
        check_cell(col, row)?;
        let mut cell = self.typed_cell(sheet, input)?;
        cell.format = self.sheets[sheet]
            .cells
            .get(&(col, row))
            .and_then(|c| c.format.clone());
        self.apply(vec![(sheet, (col, row), Some(cell))])
    }

    /// Changes many cells as one undoable edit. Nothing changes if the workbook would be too big.
    pub(crate) fn apply(
        &mut self,
        edits: Vec<(usize, Key, Option<Cell>)>,
    ) -> Result<(), SheetsError> {
        let added = edits
            .iter()
            .filter(|(s, k, c)| {
                c.as_ref().is_some_and(|c| !c.is_blank()) && !self.sheets[*s].cells.contains_key(k)
            })
            .count();
        self.room_for(added)?;
        let mut changes: Vec<Change> = Vec::with_capacity(edits.len());
        let mut seeds = Vec::with_capacity(edits.len());
        for (sheet, key, cell) in edits {
            seeds.push(gkey(sheet, key.0, key.1));
            self.put(&mut changes, sheet, key, cell);
        }
        self.recalc(&seeds);
        self.history.push(Edit::Cells(changes));
        self.compact_graph();
        Ok(())
    }

    /// Rebuilds the read graph when replaced formulas have left too many dead edges in it.
    pub(crate) fn compact_graph(&mut self) {
        if self.graph.added > self.total * 2 + 100_000 {
            self.rebuild_graph();
        }
    }

    /// Cells in `range` that exist, in order.
    pub(crate) fn keys_in(&self, sheet: usize, r: &Range) -> Vec<Key> {
        let cells = &self.sheets[sheet].cells;
        let mut keys: Vec<Key> = if area(r) <= cells.len() as u64 {
            (r.row0..=r.row1)
                .flat_map(|row| (r.col0..=r.col1).map(move |col| (col, row)))
                .filter(|k| cells.contains_key(k))
                .collect()
        } else {
            cells
                .keys()
                .filter(|(c, w)| (r.col0..=r.col1).contains(c) && (r.row0..=r.row1).contains(w))
                .copied()
                .collect()
        };
        keys.sort_unstable_by_key(|k| (k.1, k.0));
        keys
    }

    pub(crate) fn checked_range(&self, sheet: usize, range: Range) -> Result<Range, SheetsError> {
        self.sheet_ok(sheet)?;
        let r = range.norm();
        check_cell(r.col1, r.row1)?;
        Ok(r)
    }

    /// Empties the cells in `range`. Their number formats stay.
    pub fn clear(&mut self, sheet: usize, range: Range) -> Result<(), SheetsError> {
        self.run(Entry::Clear { sheet, range })
    }

    pub(crate) fn exec_clear(&mut self, sheet: usize, range: Range) -> Result<(), SheetsError> {
        let r = self.checked_range(sheet, range)?;
        let edits = self
            .keys_in(sheet, &r)
            .into_iter()
            .filter_map(|k| {
                let old = self.sheets[sheet].cells.get(&k)?;
                let mut blank = Cell::literal(Value::Empty);
                blank.format = old.format.clone();
                Some((sheet, k, Some(blank)))
            })
            .collect();
        self.apply(edits)
    }

    /// Takes the cells in `range` for a later paste.
    pub fn copy(&self, sheet: usize, range: Range) -> Result<Block, SheetsError> {
        let r = self.checked_range(sheet, range)?;
        if area(&r) > MAX_FILLED_CELLS as u64 {
            return Err(SheetsError::TooManyCells);
        }
        let cells = &self.sheets[sheet].cells;
        let rows = (r.row0..=r.row1)
            .map(|row| {
                (r.col0..=r.col1)
                    .map(|col| match cells.get(&(col, row)) {
                        Some(c) => BlockCell {
                            value: block_value(c),
                            format: c.format.as_deref().cloned(),
                        },
                        None => BlockCell {
                            value: BlockValue::Empty,
                            format: None,
                        },
                    })
                    .collect()
            })
            .collect();
        Ok(Block {
            origin: Some((r.col0, r.row0)),
            rows,
        })
    }

    /// Pastes text from outside, such as rows of tab separated values. Each piece is read as if it
    /// was typed.
    pub fn paste_text(
        &mut self,
        sheet: usize,
        col: u32,
        row: u32,
        rows: &[Vec<String>],
    ) -> Result<(), SheetsError> {
        let rows = rows
            .iter()
            .map(|r| r.iter().map(|t| text_cell(t)).collect())
            .collect();
        self.paste(sheet, col, row, Block { origin: None, rows })
    }

    /// Pastes a block with its top left cell at (`col`, `row`). Formulas copied from the grid move
    /// their relative references.
    pub fn paste(
        &mut self,
        sheet: usize,
        col: u32,
        row: u32,
        block: Block,
    ) -> Result<(), SheetsError> {
        self.run(Entry::Paste {
            sheet,
            col,
            row,
            block,
        })
    }

    pub(crate) fn exec_paste(
        &mut self,
        sheet: usize,
        col: u32,
        row: u32,
        block: &Block,
    ) -> Result<(), SheetsError> {
        self.sheet_ok(sheet)?;
        let width = block.rows.iter().map(Vec::len).max().unwrap_or(0) as u64;
        let height = block.rows.len() as u64;
        if width == 0 {
            return Ok(());
        }
        if width.saturating_mul(height) > MAX_FILLED_CELLS as u64 {
            return Err(SheetsError::TooManyCells);
        }
        if u64::from(col) + width > u64::from(MAX_COLUMNS)
            || u64::from(row) + height > u64::from(MAX_ROWS)
        {
            return Err(SheetsError::OutsideGrid);
        }
        let (dc, dr) = block.origin.map_or((0, 0), |(c, r)| {
            (i64::from(col) - i64::from(c), i64::from(row) - i64::from(r))
        });
        let mut edits = Vec::new();
        for (i, cells) in block.rows.iter().enumerate() {
            for (j, bc) in cells.iter().enumerate() {
                let key = (col + j as u32, row + i as u32);
                edits.push((sheet, key, self.block_cell(sheet, bc, dc, dr)?));
            }
        }
        self.apply(edits)
    }

    fn block_cell(
        &self,
        sheet: usize,
        bc: &BlockCell,
        dc: i64,
        dr: i64,
    ) -> Result<Option<Cell>, SheetsError> {
        let mut cell = match &bc.value {
            BlockValue::Empty => Cell::literal(Value::Empty),
            BlockValue::Number(n) if n.is_finite() => Cell::literal(Value::Num(*n)),
            BlockValue::Number(_) => Cell::literal(Value::Err(CalcError::Num)),
            BlockValue::Text(t) => {
                check_text(t)?;
                Cell::literal(Value::Text(t.clone()))
            }
            BlockValue::Bool(b) => Cell::literal(Value::Bool(*b)),
            BlockValue::Error(e) => Cell::literal(error_value(e)),
            BlockValue::Formula(f) => {
                let body = f.strip_prefix('=').unwrap_or(f);
                check_text(body)?;
                let text = shift_formula(body, dc, dr);
                let state = crate::model::compile(&text, self.context(sheet));
                Cell::formula(text, state, None)
            }
        };
        cell.format = bc.format.clone().and_then(clean).and_then(arc_format);
        Ok(Some(cell))
    }

    /// Fills the top row of `range` down over the rest. References that are not fixed with `$`
    /// move with each row.
    pub fn fill_down(&mut self, sheet: usize, range: Range) -> Result<(), SheetsError> {
        self.run(Entry::FillDown { sheet, range })
    }

    /// Fills the left column of `range` to the right over the rest.
    pub fn fill_right(&mut self, sheet: usize, range: Range) -> Result<(), SheetsError> {
        self.run(Entry::FillRight { sheet, range })
    }

    pub(crate) fn exec_fill(
        &mut self,
        sheet: usize,
        range: Range,
        down: bool,
    ) -> Result<(), SheetsError> {
        let r = self.checked_range(sheet, range)?;
        if area(&r) > MAX_FILLED_CELLS as u64 {
            return Err(SheetsError::TooManyCells);
        }
        let mut edits = Vec::new();
        let (lines, steps) = if down {
            (r.col1 - r.col0 + 1, r.row1 - r.row0)
        } else {
            (r.row1 - r.row0 + 1, r.col1 - r.col0)
        };
        for line in 0..lines {
            let src = if down {
                (r.col0 + line, r.row0)
            } else {
                (r.col0, r.row0 + line)
            };
            for step in 1..=steps {
                let (dst, dc, dr) = if down {
                    ((src.0, src.1 + step), 0, i64::from(step))
                } else {
                    ((src.0 + step, src.1), i64::from(step), 0)
                };
                edits.push((sheet, dst, self.copy_shifted(sheet, src, dc, dr)));
            }
        }
        self.apply(edits)
    }

    /// The cell at `src` as it reads moved by (`dc`, `dr`), or nothing if `src` is empty.
    fn copy_shifted(&self, sheet: usize, src: Key, dc: i64, dr: i64) -> Option<Cell> {
        let cell = self.sheets[sheet].cells.get(&src)?;
        let Content::Formula(f) = &cell.content else {
            return Some(cell.clone());
        };
        let text = shift_formula(&f.text, dc, dr);
        let state = crate::model::compile(&text, self.context(sheet));
        let kept = if text == f.text { f.kept.clone() } else { None };
        Some(Cell {
            content: Content::Formula(Box::new(Formula { text, state, kept })),
            value: Value::Empty,
            saved: false,
            format: cell.format.clone(),
        })
    }

    /// Sets how numbers in `range` are shown, such as `UGX 1,234`.
    pub fn set_format(
        &mut self,
        sheet: usize,
        range: Range,
        format: NumberFormat,
    ) -> Result<(), SheetsError> {
        self.run(Entry::SetFormat {
            sheet,
            range,
            format,
        })
    }

    pub(crate) fn exec_format(
        &mut self,
        sheet: usize,
        range: Range,
        format: &NumberFormat,
    ) -> Result<(), SheetsError> {
        let r = self.checked_range(sheet, range)?;
        let format = clean(format.clone()).ok_or(SheetsError::BadFormat)?;
        if area(&r) > MAX_FILLED_CELLS as u64 {
            return Err(SheetsError::TooManyCells);
        }
        let shared = arc_format(format);
        let cells = &self.sheets[sheet].cells;
        let mut edits = Vec::new();
        for row in r.row0..=r.row1 {
            for col in r.col0..=r.col1 {
                let mut cell = cells
                    .get(&(col, row))
                    .cloned()
                    .unwrap_or_else(|| Cell::literal(Value::Empty));
                cell.format = shared.clone();
                edits.push((sheet, (col, row), Some(cell)));
            }
        }
        self.apply(edits)
    }

    /// Sets a column's width in characters.
    pub fn set_column_width(
        &mut self,
        sheet: usize,
        col: u32,
        width: f32,
    ) -> Result<(), SheetsError> {
        self.run(Entry::SetColumnWidth { sheet, col, width })
    }

    pub(crate) fn exec_width(
        &mut self,
        sheet: usize,
        col: u32,
        width: f32,
    ) -> Result<(), SheetsError> {
        self.sheet_ok(sheet)?;
        check_cell(col, 0)?;
        if !width.is_finite() {
            return Err(SheetsError::BadFormat);
        }
        let before = self.layout_edit(sheet);
        self.sheets[sheet]
            .widths
            .insert(col, width.clamp(1.0, MAX_COLUMN_WIDTH));
        self.history.push(before);
        Ok(())
    }

    /// Freezes the top `rows` rows so they stay in view.
    pub fn set_frozen_rows(&mut self, sheet: usize, rows: u32) -> Result<(), SheetsError> {
        self.run(Entry::SetFrozenRows { sheet, rows })
    }

    pub(crate) fn exec_frozen(&mut self, sheet: usize, rows: u32) -> Result<(), SheetsError> {
        self.sheet_ok(sheet)?;
        let before = self.layout_edit(sheet);
        self.sheets[sheet].frozen_rows = rows.min(MAX_FROZEN_ROWS);
        self.history.push(before);
        Ok(())
    }

    fn layout_edit(&self, sheet: usize) -> Edit {
        let s = &self.sheets[sheet];
        Edit::Layout {
            sheet,
            widths: s.widths.clone(),
            frozen_rows: s.frozen_rows,
        }
    }
}

/// A piece of pasted text read as if it was typed.
fn text_cell(text: &str) -> BlockCell {
    let value = match text.trim_start().strip_prefix('=') {
        Some(_) => BlockValue::Formula(text.trim_start().to_string()),
        None => match typed_value(text) {
            Value::Empty => BlockValue::Empty,
            Value::Num(n) => BlockValue::Number(n),
            Value::Bool(b) => BlockValue::Bool(b),
            _ => BlockValue::Text(text.to_string()),
        },
    };
    BlockCell {
        value,
        format: None,
    }
}
