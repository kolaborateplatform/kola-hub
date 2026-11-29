//! Working formulas out in dependency order, and only the ones an edit can change.

use kh_calc::{CalcError, CellRef, CellSource, MAX_COLUMNS, Value, evaluate};

use crate::fx::FxMap;
use crate::graph::{GKey, gkey, split};
use crate::model::{Content, SheetData, State};
use crate::workbook::Workbook;

/// Cells one formula may read in total, so a short formula cannot ask for the world.
const READ_BUDGET: u64 = 4_000_000;

struct Reader<'a> {
    sheets: &'a [SheetData],
    max_row: u32,
    budget: u64,
}

impl CellSource for Reader<'_> {
    fn cell(&mut self, at: CellRef) -> Value {
        let sheet = (at.col / MAX_COLUMNS) as usize;
        self.sheets
            .get(sheet)
            .and_then(|s| s.cells.get(&(at.col % MAX_COLUMNS, at.row)))
            .map_or(Value::Empty, |c| c.value.clone())
    }

    fn max_row(&mut self) -> u32 {
        self.max_row
    }

    fn spend(&mut self, cells: u64) -> bool {
        match self.budget.checked_sub(cells) {
            Some(left) => {
                self.budget = left;
                true
            }
            None => false,
        }
    }
}

impl Workbook {
    /// The answer for a formula cell, and whether it is the value saved in the file.
    fn answer(&self, g: GKey, max_row: u32) -> Option<(Value, bool)> {
        let (sheet, col, row) = split(g);
        let cell = self.sheets.get(sheet)?.cells.get(&(col, row))?;
        let Content::Formula(f) = &cell.content else {
            return None;
        };
        let saved_or = |why: CalcError| match &f.kept {
            Some(v) => (v.clone(), true),
            None => (Value::Err(why), false),
        };
        Some(match &f.state {
            State::RefError => (Value::Err(CalcError::Ref), false),
            State::Unreadable => saved_or(CalcError::Name),
            State::Ready(expr) => {
                let mut reader = Reader {
                    sheets: &self.sheets,
                    max_row,
                    budget: READ_BUDGET,
                };
                match evaluate(expr, &mut reader) {
                    // The engine has no such name or function: show what the file saved.
                    Value::Err(CalcError::Name) => saved_or(CalcError::Name),
                    v => (v, false),
                }
            }
        })
    }

    fn is_ready(&self, g: GKey) -> bool {
        let (sheet, col, row) = split(g);
        self.sheets
            .get(sheet)
            .and_then(|s| s.cells.get(&(col, row)))
            .is_some_and(
                |c| matches!(&c.content, Content::Formula(f) if matches!(f.state, State::Ready(_))),
            )
    }

    fn set_answer(&mut self, g: GKey, value: Value, saved: bool) {
        let (sheet, col, row) = split(g);
        if let Some(cell) = self
            .sheets
            .get_mut(sheet)
            .and_then(|s| s.cells.get_mut(&(col, row)))
        {
            cell.value = value;
            cell.saved = saved;
        }
    }

    /// Every cell that could change because of `seeds`, with what each one feeds.
    fn closure(&self, seeds: &[GKey]) -> (Vec<GKey>, Vec<Vec<GKey>>) {
        let mut order: Vec<GKey> = Vec::new();
        let mut index: FxMap<GKey, usize> = FxMap::default();
        for &s in seeds {
            index.entry(s).or_insert_with(|| {
                order.push(s);
                order.len() - 1
            });
        }
        let mut feeds = Vec::with_capacity(order.len());
        let mut at = 0;
        while at < order.len() {
            let next = self.graph.dependants(order[at]);
            let next: Vec<GKey> = next.into_iter().filter(|d| self.is_ready(*d)).collect();
            for &d in &next {
                index.entry(d).or_insert_with(|| {
                    order.push(d);
                    order.len() - 1
                });
            }
            feeds.push(next);
            at += 1;
        }
        (order, feeds)
    }

    /// Works out `seeds` and everything that reads them. Formulas that depend on each other in a
    /// circle get `#CIRC!`.
    pub(crate) fn recalc(&mut self, seeds: &[GKey]) {
        if self.recalc_once(seeds).is_none() {
            return;
        }
        // Edges of replaced formulas can be stale and fake a circle, so look again on a clean graph.
        self.rebuild_graph();
        if let Some((order, waiting)) = self.recalc_once(seeds) {
            self.mark_circular(&order, &waiting);
        }
    }

    fn recalc_once(&mut self, seeds: &[GKey]) -> Option<(Vec<GKey>, Vec<u32>)> {
        let (order, feeds) = self.closure(seeds);
        let index: FxMap<GKey, usize> = order.iter().enumerate().map(|(i, g)| (*g, i)).collect();
        let mut waiting = vec![0u32; order.len()];
        for d in feeds.iter().flatten() {
            waiting[index[d]] += 1;
        }
        let max_row = self.max_row();
        let mut ready: Vec<usize> = (0..order.len()).filter(|i| waiting[*i] == 0).collect();
        let mut done = 0usize;
        while let Some(i) = ready.pop() {
            done += 1;
            if let Some((v, saved)) = self.answer(order[i], max_row) {
                self.set_answer(order[i], v, saved);
            }
            for d in &feeds[i] {
                let w = &mut waiting[index[d]];
                *w -= 1;
                if *w == 0 {
                    ready.push(index[d]);
                }
            }
        }
        (done < order.len()).then_some((order, waiting))
    }

    fn mark_circular(&mut self, order: &[GKey], waiting: &[u32]) {
        for (g, w) in order.iter().zip(waiting) {
            if *w > 0 {
                self.set_answer(*g, Value::Err(CalcError::Circular), false);
            }
        }
    }

    /// Rebuilds who-reads-whom from every formula.
    pub(crate) fn rebuild_graph(&mut self) {
        self.graph.clear();
        for (s, sheet) in self.sheets.iter().enumerate() {
            for (&(col, row), cell) in &sheet.cells {
                if let Content::Formula(f) = &cell.content
                    && let State::Ready(expr) = &f.state
                {
                    self.graph.add(gkey(s, col, row), expr);
                }
            }
        }
    }

    /// Rebuilds the graph and works every formula out.
    pub(crate) fn recalc_all(&mut self) {
        self.rebuild_graph();
        let mut seeds = Vec::new();
        for (s, sheet) in self.sheets.iter().enumerate() {
            for (&(col, row), cell) in &sheet.cells {
                if cell.is_formula() {
                    seeds.push(gkey(s, col, row));
                }
            }
        }
        self.recalc(&seeds);
    }
}
