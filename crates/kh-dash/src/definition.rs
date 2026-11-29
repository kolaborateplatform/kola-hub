//! The saved dashboard definition: a small JSON file that names columns, never paths.

use crate::values::parse_iso_date;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

/// The definition version this build writes and the newest it can read.
pub const DEFINITION_VERSION: u32 = 1;
/// Most number tiles on one dashboard.
pub const MAX_TILES: usize = 24;
/// Most filters on one dashboard.
pub const MAX_FILTERS: usize = 12;
/// Most charts on one dashboard.
pub const MAX_CHARTS: usize = 24;
/// Most groups in one chart. More are combined into one called Other.
pub const MAX_GROUPS: usize = 500;
/// Most series in one chart. More are combined into one called Other.
pub const MAX_SERIES: usize = 12;
/// Most dots a scatter chart carries. More are thinned evenly.
pub const MAX_POINTS: usize = 10_000;
/// Largest definition file that is read.
pub const MAX_DEFINITION_BYTES: u64 = 1 << 20;
const MAX_TEXT_BYTES: usize = 500;
const MAX_ONE_OF: usize = 500;

/// Why a definition could not be read, saved or used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DashError {
    /// The file is not a dashboard.
    Unreadable(String),
    /// The file was saved by a newer Kola Hub.
    TooNew {
        /// Version in the file.
        found: u64,
        /// Newest version this build reads.
        supported: u32,
    },
    /// The file is larger than [`MAX_DEFINITION_BYTES`].
    TooLarge,
    /// The dashboard asks for something that cannot work, in plain words.
    Invalid(String),
    /// Reading or writing failed.
    Io(String),
}

impl std::fmt::Display for DashError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DashError::Unreadable(why) => {
                write!(f, "this is not a dashboard Kola Hub can read ({why})")
            }
            DashError::TooNew { found, supported } => write!(
                f,
                "this dashboard was made by a newer Kola Hub (version {found}, this one reads up to {supported}). Update Kola Hub to open it"
            ),
            DashError::TooLarge => write!(f, "this dashboard file is too large to open"),
            DashError::Invalid(why) => write!(f, "{why}"),
            DashError::Io(why) => write!(f, "the dashboard could not be read or saved ({why})"),
        }
    }
}

impl std::error::Error for DashError {}

/// How a column is boiled down to one number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Aggregate {
    /// Add the numbers up.
    Sum,
    /// Count rows, or the filled cells when a column is named.
    Count,
    /// Mean of the numbers.
    Average,
    /// Smallest number.
    Smallest,
    /// Largest number.
    Largest,
    /// Middle value. With an even count, the mean of the two in the middle.
    Middle,
}

/// One number on the page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Tile {
    /// Label shown above the number.
    pub title: String,
    /// How to boil the column down.
    pub aggregate: Aggregate,
    /// The column. Optional only for a count of rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<String>,
}

/// A rule that keeps only some rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Filter {
    /// The column the rule looks at.
    pub column: String,
    /// The rule.
    pub test: Test,
}

/// What a filter asks of a cell. Number and date rules drop cells they cannot read and count them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Test {
    /// Same text.
    Equals {
        /// Text to match exactly.
        value: String,
    },
    /// Different text.
    NotEquals {
        /// Text to avoid.
        value: String,
    },
    /// Same as any of these texts.
    OneOf {
        /// The allowed texts.
        values: Vec<String>,
    },
    /// Holds this text, ignoring capital letters.
    Contains {
        /// Text to look for.
        text: String,
    },
    /// A number at or above this.
    AtLeast {
        /// Lower bound.
        value: f64,
    },
    /// A number at or below this.
    AtMost {
        /// Upper bound.
        value: f64,
    },
    /// A number from `min` to `max`, both included.
    Between {
        /// Lower bound.
        min: f64,
        /// Upper bound.
        max: f64,
    },
    /// A `YYYY-MM-DD` date inside the range. Either end may be left open.
    DateBetween {
        /// First day, included.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        /// Last day, included.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
    },
}

/// The kinds of chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChartKind {
    /// One bar per group.
    Bar,
    /// One bar per group, split by a second column.
    StackedBar,
    /// A line over groups, one line per series.
    Line,
    /// Filled areas over groups, one per series.
    Area,
    /// Slices of a whole.
    Pie,
    /// A pie with a hole.
    Donut,
    /// Dots from two number columns.
    Scatter,
}

/// How rows are put into groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupBy {
    /// One group per distinct cell text.
    Value,
    /// One group per month of a `YYYY-MM-DD` column, named `YYYY-MM`.
    Month,
    /// One group per ISO week of a `YYYY-MM-DD` column, named `YYYY-Www`.
    Week,
}

/// The order of value groups. Dates are always in time order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Order {
    /// Alphabetical.
    #[default]
    Label,
    /// Biggest total first.
    Largest,
    /// Smallest total first.
    Smallest,
}

/// The column a chart groups by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Group {
    /// The column.
    pub column: String,
    /// By cell text, month or week.
    pub by: GroupBy,
    /// Order of value groups.
    #[serde(default)]
    pub order: Order,
}

/// The number a chart draws for each group.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Measure {
    /// How to boil the column down.
    pub aggregate: Aggregate,
    /// The column. Optional only for a count of rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<String>,
}

/// One chart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Chart {
    /// Title above the chart.
    pub title: String,
    /// Which kind.
    pub kind: ChartKind,
    /// What to group by. Every kind except scatter needs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<Group>,
    /// What to draw per group. Left out means a count of rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure: Option<Measure>,
    /// A second column that splits each group. Required for stacked bars, optional for line and area.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
    /// Scatter only: the number column across.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<String>,
    /// Scatter only: the number column up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<String>,
}

/// A whole dashboard: numbers, rules and charts, tied to column names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Dashboard {
    /// Format version, see [`DEFINITION_VERSION`].
    pub version: u32,
    /// The name shown on the page.
    pub name: String,
    /// Number tiles, in page order.
    #[serde(default)]
    pub tiles: Vec<Tile>,
    /// Rules applied to every tile and chart.
    #[serde(default)]
    pub filters: Vec<Filter>,
    /// Charts, in page order.
    #[serde(default)]
    pub charts: Vec<Chart>,
}

fn invalid(why: impl Into<String>) -> DashError {
    DashError::Invalid(why.into())
}

fn check_text(what: &str, text: &str) -> Result<(), DashError> {
    if text.len() > MAX_TEXT_BYTES {
        return Err(invalid(format!("{what} is too long")));
    }
    Ok(())
}

fn check_limit(what: &str, count: usize, limit: usize) -> Result<(), DashError> {
    if count > limit {
        return Err(invalid(format!(
            "a dashboard can have at most {limit} {what}"
        )));
    }
    Ok(())
}

impl Dashboard {
    /// An empty dashboard.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            version: DEFINITION_VERSION,
            name: name.into(),
            tiles: Vec::new(),
            filters: Vec::new(),
            charts: Vec::new(),
        }
    }

    /// Checks the dashboard asks for something that can work. Column names are checked against a
    /// table later, by [`crate::evaluate`].
    pub fn validate(&self) -> Result<(), DashError> {
        if self.version == 0 || self.version > DEFINITION_VERSION {
            return Err(invalid("the dashboard has an unknown version"));
        }
        check_text("the dashboard name", &self.name)?;
        check_limit("number tiles", self.tiles.len(), MAX_TILES)?;
        check_limit("filters", self.filters.len(), MAX_FILTERS)?;
        check_limit("charts", self.charts.len(), MAX_CHARTS)?;
        for (i, t) in self.tiles.iter().enumerate() {
            let at = format!("number tile {}", i + 1);
            check_text(&at, &t.title)?;
            check_measure(&at, t.aggregate, t.column.as_deref())?;
        }
        for (i, f) in self.filters.iter().enumerate() {
            check_filter(&format!("filter {}", i + 1), f)?;
        }
        for (i, c) in self.charts.iter().enumerate() {
            check_chart(&format!("chart {}", i + 1), c)?;
        }
        Ok(())
    }
}

fn check_measure(at: &str, aggregate: Aggregate, column: Option<&str>) -> Result<(), DashError> {
    if let Some(c) = column {
        check_text(at, c)?;
    } else if aggregate != Aggregate::Count {
        return Err(invalid(format!("{at} needs a column")));
    }
    Ok(())
}

fn check_filter(at: &str, f: &Filter) -> Result<(), DashError> {
    check_text(at, &f.column)?;
    match &f.test {
        Test::Equals { value } | Test::NotEquals { value } => check_text(at, value),
        Test::Contains { text } => check_text(at, text),
        Test::OneOf { values } => {
            check_limit("choices in one filter", values.len(), MAX_ONE_OF)?;
            values.iter().try_for_each(|v| check_text(at, v))
        }
        Test::Between { min, max } if min > max => Err(invalid(format!(
            "{at} has its smallest number above its largest"
        ))),
        Test::DateBetween { from, to } => {
            for end in [from, to].into_iter().flatten() {
                if parse_iso_date(end).is_none() {
                    return Err(invalid(format!(
                        "{at} has a date that is not written YYYY-MM-DD"
                    )));
                }
            }
            match (from, to) {
                (Some(a), Some(b)) if a > b => Err(invalid(format!("{at} starts after it ends"))),
                _ => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

fn check_chart(at: &str, c: &Chart) -> Result<(), DashError> {
    check_text(at, &c.title)?;
    if c.kind == ChartKind::Scatter {
        if c.group.is_some() || c.measure.is_some() || c.stack.is_some() {
            return Err(invalid(format!(
                "{at} is a scatter chart, which only takes an across and an up column"
            )));
        }
        return match (&c.x, &c.y) {
            (Some(x), Some(y)) => check_text(at, x).and(check_text(at, y)),
            _ => Err(invalid(format!(
                "{at} needs a column across and a column up"
            ))),
        };
    }
    if c.x.is_some() || c.y.is_some() {
        return Err(invalid(format!(
            "{at} has across and up columns, which only a scatter chart uses"
        )));
    }
    let Some(group) = &c.group else {
        return Err(invalid(format!("{at} needs a column to group by")));
    };
    check_text(at, &group.column)?;
    if let Some(m) = &c.measure {
        check_measure(at, m.aggregate, m.column.as_deref())?;
    }
    let may_stack = matches!(
        c.kind,
        ChartKind::StackedBar | ChartKind::Line | ChartKind::Area
    );
    match (&c.stack, c.kind) {
        (None, ChartKind::StackedBar) => Err(invalid(format!(
            "{at} is a stacked bar chart and needs a column to split by"
        ))),
        (Some(_), _) if !may_stack => {
            Err(invalid(format!("{at} cannot be split by a second column")))
        }
        (Some(s), _) => check_text(at, s),
        _ => Ok(()),
    }
}

/// Reads a dashboard definition. A newer version is refused, never half read.
pub fn load_definition<R: Read>(reader: R) -> Result<Dashboard, DashError> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_DEFINITION_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| DashError::Io(e.kind().to_string()))?;
    if bytes.len() as u64 > MAX_DEFINITION_BYTES {
        return Err(DashError::TooLarge);
    }
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| DashError::Unreadable(e.to_string()))?;
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| DashError::Unreadable("it has no version".to_owned()))?;
    if version > u64::from(DEFINITION_VERSION) {
        return Err(DashError::TooNew {
            found: version,
            supported: DEFINITION_VERSION,
        });
    }
    let dashboard: Dashboard =
        serde_json::from_value(value).map_err(|e| DashError::Unreadable(e.to_string()))?;
    dashboard.validate()?;
    Ok(dashboard)
}

/// Writes a dashboard definition as readable JSON. The caller chooses where it goes and saves it
/// atomically.
pub fn save_definition<W: Write>(dashboard: &Dashboard, mut writer: W) -> Result<(), DashError> {
    dashboard.validate()?;
    serde_json::to_writer_pretty(&mut writer, dashboard)
        .map_err(|e| DashError::Io(e.to_string()))?;
    writer
        .write_all(b"\n")
        .map_err(|e| DashError::Io(e.kind().to_string()))
}
