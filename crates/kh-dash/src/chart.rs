//! Chart data: groups, series and scatter dots.

use crate::agg::Acc;
use crate::definition::{
    Aggregate, Chart, ChartKind, GroupBy, MAX_GROUPS, MAX_POINTS, MAX_SERIES, Order,
};
use crate::eval::Cols;
use crate::result::{Category, ChartResult, Problems, Role, Series, Skipped};
use crate::values::{Cell, DateReader, Read, classify, iso_week};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

const EMPTY_LABEL: &str = "(empty)";
const OTHER_LABEL: &str = "Other";

#[derive(Clone)]
struct Label {
    text: String,
    role: Role,
    /// Time order for date groups.
    sort: u32,
}

/// Hands out a small number for each distinct group, without allocating on repeats.
#[derive(Default)]
struct Grouper {
    text: HashMap<String, usize>,
    keyed: HashMap<u32, usize>,
    empty: Option<usize>,
    other: Option<usize>,
    labels: Vec<Label>,
}

impl Grouper {
    fn push(&mut self, label: Label) -> usize {
        self.labels.push(label);
        self.labels.len() - 1
    }

    fn text(&mut self, s: &str) -> usize {
        // A cell of only spaces is as empty as a cell of nothing.
        if s.trim().is_empty() {
            if let Some(id) = self.empty {
                return id;
            }
            let id = self.push(Label {
                text: EMPTY_LABEL.to_owned(),
                role: Role::Empty,
                sort: 0,
            });
            self.empty = Some(id);
            return id;
        }
        if let Some(&id) = self.text.get(s) {
            return id;
        }
        let id = self.push(Label {
            text: s.to_owned(),
            role: Role::Normal,
            sort: 0,
        });
        self.text.insert(s.to_owned(), id);
        id
    }

    /// The shared group for everything that fell outside the cap.
    fn other(&mut self) -> usize {
        if let Some(id) = self.other {
            return id;
        }
        let id = self.push(Label {
            text: OTHER_LABEL.to_owned(),
            role: Role::Other,
            sort: u32::MAX,
        });
        self.other = Some(id);
        id
    }

    fn keyed(&mut self, key: u32, name: impl FnOnce() -> String) -> usize {
        if let Some(&id) = self.keyed.get(&key) {
            return id;
        }
        let id = self.push(Label {
            text: name(),
            role: Role::Normal,
            sort: key,
        });
        self.keyed.insert(key, id);
        id
    }
}

/// What a row belongs to, borrowed from the table so counting it costs no allocation.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key<'a> {
    Text(&'a str),
    Empty,
    Dated(u32),
}

enum Skip {
    Empty,
    Unreadable,
    Ambiguous,
}

fn text_key(cell: &str) -> Key<'_> {
    if cell.trim().is_empty() {
        Key::Empty
    } else {
        Key::Text(cell)
    }
}

fn group_key<'a>(by: GroupBy, cell: &'a str, dates: &DateReader) -> Result<Key<'a>, Skip> {
    if by == GroupBy::Value {
        return Ok(text_key(cell));
    }
    let date = match dates.read(cell) {
        Read::Date(d) => d,
        Read::Empty => return Err(Skip::Empty),
        Read::Ambiguous => return Err(Skip::Ambiguous),
        Read::Unreadable => return Err(Skip::Unreadable),
    };
    Ok(Key::Dated(if by == GroupBy::Month {
        date.year * 12 + date.month - 1
    } else {
        let (y, w) = iso_week(date);
        y * 100 + w
    }))
}

fn key_name(by: GroupBy, key: Key<'_>) -> Cow<'_, str> {
    match key {
        Key::Text(s) => Cow::Borrowed(s),
        Key::Empty => Cow::Borrowed(EMPTY_LABEL),
        Key::Dated(k) if by == GroupBy::Month => {
            Cow::Owned(format!("{:04}-{:02}", k / 12, k % 12 + 1))
        }
        Key::Dated(k) => Cow::Owned(format!("{:04}-W{:02}", k / 100, k % 100)),
    }
}

/// Counts rows per key first, so that only the keys that survive the cap ever get a running total.
/// The rest are named here and sent to Other while rows are added up, which keeps memory to the
/// cap and leaves the totals exact. Text groups keep the most filled ones. Date groups keep the
/// most recent ones, so the chart stays in time order and Other holds only earlier periods.
fn dropped_keys<'a>(
    keys: impl Iterator<Item = Key<'a>>,
    by: GroupBy,
    limit: usize,
) -> HashSet<Key<'a>> {
    let mut rows: HashMap<Key, usize> = HashMap::new();
    for k in keys {
        *rows.entry(k).or_insert(0) += 1;
    }
    if rows.len() <= limit {
        return HashSet::new();
    }
    let mut ranked: Vec<(Key, usize)> = rows.into_iter().collect();
    ranked.sort_by(|a, b| match (a.0, b.0) {
        (Key::Dated(x), Key::Dated(y)) => y.cmp(&x),
        _ => {
            b.1.cmp(&a.1)
                .then_with(|| key_name(by, a.0).cmp(&key_name(by, b.0)))
        }
    });
    ranked.into_iter().skip(limit - 1).map(|(k, _)| k).collect()
}

/// Which old group each new one came from, after the cap.
struct Remap {
    map: Vec<usize>,
    labels: Vec<Label>,
    combined: usize,
}

/// Keeps the most filled groups and folds the rest into Other, so a cap never hides rows.
fn cap(labels: Vec<Label>, rows: &[usize], limit: usize) -> Remap {
    if labels.len() <= limit {
        return Remap {
            map: (0..labels.len()).collect(),
            labels,
            combined: 0,
        };
    }
    let mut rank: Vec<usize> = (0..labels.len()).collect();
    rank.sort_by(|&a, &b| {
        rows[b]
            .cmp(&rows[a])
            .then_with(|| labels[a].text.cmp(&labels[b].text))
    });
    let mut keep = vec![false; labels.len()];
    for &i in rank.iter().take(limit - 1) {
        keep[i] = true;
    }
    let other = keep.iter().filter(|k| **k).count();
    let mut map = vec![other; labels.len()];
    let mut kept = Vec::with_capacity(limit);
    for (i, label) in labels.into_iter().enumerate() {
        if keep[i] {
            map[i] = kept.len();
            kept.push(label);
        }
    }
    let combined = map.iter().filter(|&&m| m == other).count();
    kept.push(Label {
        text: OTHER_LABEL.to_owned(),
        role: Role::Other,
        sort: u32::MAX,
    });
    Remap {
        map,
        labels: kept,
        combined,
    }
}

fn rows_per_id(
    accs: &HashMap<(usize, usize), Acc>,
    n: usize,
    pick: impl Fn(&(usize, usize)) -> usize,
) -> Vec<usize> {
    let mut rows = vec![0; n];
    for (k, a) in accs {
        rows[pick(k)] += a.rows;
    }
    rows
}

fn blocked_result(chart: &Chart, problems: Problems) -> ChartResult {
    ChartResult {
        title: chart.title.clone(),
        kind: chart.kind,
        categories: Vec::new(),
        series: Vec::new(),
        groups_combined: 0,
        series_combined: 0,
        points_total: 0,
        points_shown: 0,
        negative_dropped: 0,
        skipped: Skipped::default(),
        blocked: Some(problems),
    }
}

pub(crate) fn build(
    chart: &Chart,
    cols: &Cols,
    matched: &[usize],
    inherited: &Problems,
) -> ChartResult {
    let mut problems = inherited.clone();
    let mut need =
        |name: &Option<String>| name.as_deref().and_then(|n| cols.need(n, &mut problems));
    if chart.kind == ChartKind::Scatter {
        let (x, y) = (need(&chart.x), need(&chart.y));
        return match (x, y) {
            (Some(x), Some(y)) if problems.is_empty() => scatter(chart, cols, matched, x, y),
            _ => blocked_result(chart, problems),
        };
    }
    let group_name = chart.group.as_ref().map(|g| g.column.clone());
    let group = need(&group_name);
    let measure_col = need(&chart.measure.as_ref().and_then(|m| m.column.clone()));
    let stack = need(&chart.stack);
    match group {
        Some(g) if problems.is_empty() => grouped(chart, cols, matched, g, measure_col, stack),
        _ => blocked_result(chart, problems),
    }
}

fn grouped(
    chart: &Chart,
    cols: &Cols,
    matched: &[usize],
    gcol: usize,
    mcol: Option<usize>,
    scol: Option<usize>,
) -> ChartResult {
    let mut result = blocked_result(chart, Problems::default());
    result.blocked = None;
    let Some(group) = &chart.group else {
        return result;
    };
    let dates = if group.by == GroupBy::Value {
        DateReader::for_column(std::iter::empty())
    } else {
        cols.date_reader(gcol)
    };
    let aggregate = chart
        .measure
        .as_ref()
        .map_or(Aggregate::Count, |m| m.aggregate);
    let mut skipped = Skipped::default();
    let commas = mcol
        .filter(|_| aggregate != Aggregate::Count)
        .map(|c| cols.comma_watch(c));
    let (mut groups, mut stacks) = (Grouper::default(), Grouper::default());
    let gkeys = || {
        matched
            .iter()
            .filter_map(|&r| group_key(group.by, cols.cell(gcol, r), &dates).ok())
    };
    let g_drop = dropped_keys(gkeys(), group.by, MAX_GROUPS);
    let s_drop = match scol {
        Some(c) => dropped_keys(
            matched.iter().map(|&r| text_key(cols.cell(c, r))),
            GroupBy::Value,
            MAX_SERIES,
        ),
        None => HashSet::new(),
    };
    let mut accs: HashMap<(usize, usize), Acc> = HashMap::new();
    for &r in matched {
        let key = match group_key(group.by, cols.cell(gcol, r), &dates) {
            Ok(k) => k,
            Err(Skip::Empty) => {
                skipped.empty_dates += 1;
                continue;
            }
            Err(Skip::Unreadable) => {
                skipped.unreadable_dates += 1;
                continue;
            }
            Err(Skip::Ambiguous) => {
                skipped.ambiguous_dates += 1;
                continue;
            }
        };
        let gid = if g_drop.contains(&key) {
            groups.other()
        } else {
            match key {
                Key::Text(s) => groups.text(s),
                Key::Empty => groups.text(""),
                Key::Dated(k) => groups.keyed(k, || key_name(group.by, key).into_owned()),
            }
        };
        let sid = match scol {
            None => 0,
            Some(c) => {
                let sk = text_key(cols.cell(c, r));
                if s_drop.contains(&sk) {
                    stacks.other()
                } else {
                    stacks.text(cols.cell(c, r))
                }
            }
        };
        let cell = mcol.map_or(Cell::Empty, |c| classify(cols.cell(c, r)));
        if let (Some(w), Some(c)) = (&commas, mcol) {
            skipped.decimal_commas += usize::from(w.doubts(cols.cell(c, r)));
        }
        if aggregate != Aggregate::Count && mcol.is_some() {
            match cell {
                Cell::Empty => skipped.empty_cells += 1,
                Cell::Text => skipped.not_numbers += 1,
                Cell::Number(_) => {}
            }
        }
        accs.entry((gid, sid))
            .or_insert_with(|| Acc::new(aggregate))
            .add(cell);
    }
    result.skipped = skipped;
    if scol.is_none() {
        stacks.text("");
        stacks.labels[0] = Label {
            text: chart.title.clone(),
            role: Role::Normal,
            sort: 0,
        };
    }
    let g_rows = rows_per_id(&accs, groups.labels.len(), |k| k.0);
    let s_rows = rows_per_id(&accs, stacks.labels.len(), |k| k.1);
    let (gmap, smap) = (
        cap(groups.labels, &g_rows, MAX_GROUPS),
        cap(stacks.labels, &s_rows, MAX_SERIES),
    );
    result.groups_combined = g_drop.len() + gmap.combined;
    result.series_combined = s_drop.len() + smap.combined;
    let mut merged: HashMap<(usize, usize), Acc> = HashMap::new();
    for ((g, s), acc) in accs {
        let key = (gmap.map[g], smap.map[s]);
        match merged.get_mut(&key) {
            Some(slot) => slot.merge(acc),
            None => {
                merged.insert(key, acc);
            }
        }
    }
    let has_col = mcol.is_some();
    let value = |merged: &mut HashMap<(usize, usize), Acc>, g: usize, s: usize| match merged
        .get_mut(&(g, s))
    {
        Some(a) => a.value(aggregate, has_col),
        None => (aggregate == Aggregate::Count).then_some(0.0),
    };
    let s_order = ordered(&smap.labels, |_, _| std::cmp::Ordering::Equal, true);
    let mut g_order: Vec<usize> = (0..gmap.labels.len()).collect();
    let totals: Vec<f64> =
        if matches!(group.order, Order::Largest | Order::Smallest) && group.by == GroupBy::Value {
            let n = smap.labels.len();
            (0..gmap.labels.len())
                .map(|g| (0..n).filter_map(|s| value(&mut merged, g, s)).sum())
                .collect()
        } else {
            Vec::new()
        };
    let by_group = |a: usize, b: usize| -> std::cmp::Ordering {
        let (la, lb) = (&gmap.labels[a], &gmap.labels[b]);
        if group.by != GroupBy::Value {
            return la.sort.cmp(&lb.sort);
        }
        match group.order {
            Order::Label => std::cmp::Ordering::Equal,
            Order::Largest => totals[b].total_cmp(&totals[a]),
            Order::Smallest => totals[a].total_cmp(&totals[b]),
        }
    };
    let dated = group.by != GroupBy::Value;
    g_order.sort_by(|&a, &b| {
        let (la, lb) = (&gmap.labels[a], &gmap.labels[b]);
        // Earlier periods combined into Other come first, where they sit in time.
        let first = |l: &Label| u8::from(l.role != Role::Other);
        let place = if dated {
            first(la).cmp(&first(lb))
        } else {
            special_last(la, lb)
        };
        place
            .then_with(|| by_group(a, b))
            .then_with(|| text_order(&gmap.labels[a].text, &gmap.labels[b].text))
    });
    let mut series: Vec<Series> = s_order
        .iter()
        .map(|&s| Series {
            name: smap.labels[s].text.clone(),
            role: smap.labels[s].role,
            values: g_order.iter().map(|&g| value(&mut merged, g, s)).collect(),
            points: Vec::new(),
        })
        .collect();
    let mut categories: Vec<Category> = g_order
        .iter()
        .map(|&g| Category {
            label: gmap.labels[g].text.clone(),
            role: gmap.labels[g].role,
        })
        .collect();
    if matches!(chart.kind, ChartKind::Pie | ChartKind::Donut) {
        result.negative_dropped = drop_slices(&mut categories, &mut series);
    }
    result.categories = categories;
    result.series = series;
    result
}

/// A pie cannot show a slice below zero. A group with nothing to show is dropped too.
fn drop_slices(categories: &mut Vec<Category>, series: &mut [Series]) -> usize {
    let Some(first) = series.first_mut() else {
        return 0;
    };
    let negative = first
        .values
        .iter()
        .filter(|v| v.is_some_and(|x| x < 0.0))
        .count();
    let keep: Vec<bool> = first
        .values
        .iter()
        .map(|v| v.is_some_and(|x| x >= 0.0))
        .collect();
    let mut i = 0;
    categories.retain(|_| {
        i += 1;
        keep[i - 1]
    });
    for s in series {
        let mut i = 0;
        s.values.retain(|_| {
            i += 1;
            keep[i - 1]
        });
    }
    negative
}

fn special_last(a: &Label, b: &Label) -> std::cmp::Ordering {
    let rank = |l: &Label| match l.role {
        Role::Normal => 0,
        Role::Empty => 1,
        Role::Other => 2,
    };
    rank(a).cmp(&rank(b))
}

fn text_order(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

fn ordered(
    labels: &[Label],
    tie: impl Fn(usize, usize) -> std::cmp::Ordering,
    by_text: bool,
) -> Vec<usize> {
    let mut order: Vec<usize> = (0..labels.len()).collect();
    order.sort_by(|&a, &b| {
        special_last(&labels[a], &labels[b])
            .then_with(|| tie(a, b))
            .then_with(|| {
                if by_text {
                    text_order(&labels[a].text, &labels[b].text)
                } else {
                    std::cmp::Ordering::Equal
                }
            })
    });
    order
}

fn scatter(chart: &Chart, cols: &Cols, matched: &[usize], xcol: usize, ycol: usize) -> ChartResult {
    let mut result = blocked_result(chart, Problems::default());
    result.blocked = None;
    // Count first, then keep only the dots that will be drawn, so a huge table never piles up.
    let read = |r: usize| (classify(cols.cell(xcol, r)), classify(cols.cell(ycol, r)));
    let mut total = 0;
    let (xwatch, ywatch) = (cols.comma_watch(xcol), cols.comma_watch(ycol));
    for &r in matched {
        result.skipped.decimal_commas += usize::from(xwatch.doubts(cols.cell(xcol, r)))
            + usize::from(ywatch.doubts(cols.cell(ycol, r)));
        match read(r) {
            (Cell::Number(_), Cell::Number(_)) => total += 1,
            (Cell::Empty, _) | (_, Cell::Empty) => result.skipped.empty_cells += 1,
            _ => result.skipped.not_numbers += 1,
        }
    }
    result.points_total = total;
    let mut dots: Vec<[f64; 2]> = Vec::with_capacity(total.min(MAX_POINTS));
    let (mut seen, mut next) = (0, 0);
    for &r in matched {
        if let (Cell::Number(x), Cell::Number(y)) = read(r) {
            if total <= MAX_POINTS {
                dots.push([x, y]);
            } else if dots.len() < MAX_POINTS && seen == next {
                dots.push([x, y]);
                // Widened so a big table cannot overflow on a 32 bit computer.
                next = (dots.len() as u64 * total as u64 / MAX_POINTS as u64) as usize;
            }
            seen += 1;
        }
    }
    result.points_shown = dots.len();
    result.series.push(Series {
        name: chart.title.clone(),
        role: Role::Normal,
        values: Vec::new(),
        points: dots,
    });
    result
}
