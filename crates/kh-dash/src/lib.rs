//! The Dashboards engine: a saved definition, and the numbers and chart data it gives over a table.
//!
//! A dashboard names columns, never files. [`evaluate`] reads a [`kh_core::Table`] and returns
//! number tiles and chart series ready to draw. Nothing is guessed: a cell that is not a number is
//! counted and reported, never taken as zero; a date that is not real, or whose day and month order cannot be told, is counted
//! and left out; a column the table lacks is named, and what depends on it is not drawn.
//!
//! Definitions are read from any `Read` and written to any `Write`, so this crate holds no paths.
//!
//! ```
//! use kh_core::TableBuilder;
//! use kh_dash::{Aggregate, Dashboard, Tile, evaluate};
//!
//! let mut b = TableBuilder::new(&["market", "amount"]).unwrap();
//! b.push_row(&["Owino", "50"]).unwrap();
//! b.push_row(&["Kisenyi", "25.5"]).unwrap();
//! let table = b.finish();
//!
//! let mut dash = Dashboard::new("Sales");
//! dash.tiles.push(Tile { title: "Total".into(), aggregate: Aggregate::Sum, column: Some("amount".into()) });
//! let result = evaluate(&dash, &table).unwrap();
//! assert_eq!(result.tiles[0].value, Some(75.5));
//! ```

mod agg;
mod chart;
mod definition;
mod eval;
mod filter;
mod result;
mod values;

pub use definition::{
    Aggregate, Chart, ChartKind, DEFINITION_VERSION, DashError, Dashboard, Filter, Group, GroupBy,
    MAX_CHARTS, MAX_DEFINITION_BYTES, MAX_FILTERS, MAX_GROUPS, MAX_POINTS, MAX_SERIES, MAX_TILES,
    Measure, Order, Test, Tile, load_definition, save_definition,
};
pub use eval::{check_columns, evaluate};
pub use result::{
    Category, ChartResult, Evaluation, FilterResult, Problems, Role, Series, Skipped, TileResult,
};
