//! Writes real Dashboards results as TypeScript, so the compiler can compare them with
//! `ui/src/screens/dashboards/types.ts`. `scripts/check-contract.sh` type checks the file.

use std::fmt::Write as _;
use std::fs;

use kh_dash::{Aggregate, Chart, ChartKind, Filter, Group, GroupBy, Measure, Order, Test, Tile};
use serde::Serialize;

use super::*;
use crate::projects::tests::shell_with_project;

const SALES: &str = "date,market,amount\n2026-01-05,Owino,100\n2026-01-20,Kisenyi,50\n\
2026-02-01,Owino,25.5\n2026-02-02,Owino,abc\n";

fn add(out: &mut String, name: &str, ty: &str, value: &impl Serialize) {
    let json = serde_json::to_string(value).expect("json");
    writeln!(out, "export const {name}: {ty} = {json};").expect("write");
}

fn full_dashboard() -> Dashboard {
    let mut d = Dashboard::new("Sales");
    d.tiles.push(Tile {
        title: "Total".into(),
        aggregate: Aggregate::Sum,
        column: Some("amount".into()),
    });
    d.tiles.push(Tile {
        title: "Rows".into(),
        aggregate: Aggregate::Count,
        column: None,
    });
    let tests = [
        Test::Equals { value: "a".into() },
        Test::NotEquals { value: "a".into() },
        Test::OneOf {
            values: vec!["a".into()],
        },
        Test::Contains { text: "a".into() },
        Test::AtLeast { value: 1.0 },
        Test::AtMost { value: 1.0 },
        Test::Between { min: 1.0, max: 2.0 },
        Test::DateBetween {
            from: Some("2026-01-01".into()),
            to: None,
        },
    ];
    d.filters = tests
        .into_iter()
        .map(|test| Filter {
            column: "market".into(),
            test,
        })
        .collect();
    let mut bar = Chart {
        title: "By market".into(),
        kind: ChartKind::StackedBar,
        group: Some(Group {
            column: "date".into(),
            by: GroupBy::Month,
            order: Order::Largest,
        }),
        measure: Some(Measure {
            aggregate: Aggregate::Sum,
            column: Some("amount".into()),
        }),
        stack: Some("market".into()),
        x: None,
        y: None,
    };
    d.charts.push(bar.clone());
    bar.kind = ChartKind::Scatter;
    (bar.group, bar.measure, bar.stack) = (None, None, None);
    (bar.x, bar.y) = (Some("amount".into()), Some("amount".into()));
    d.charts.push(bar);
    d
}

#[test]
fn dashboards_command_results_can_be_written_as_typescript() {
    let (_data, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("sales.csv"), SALES).expect("csv");
    let files = dash_files(&shell, &view.id).expect("files");
    let mut text = String::new();
    add(&mut text, "files", "DashFiles", &files);
    let csv = files.tables[0].id.clone();
    add(
        &mut text,
        "sheets",
        "string[]",
        &dash_sheets(&shell, &view.id, &csv).expect("sheets"),
    );
    let session = dash_open_source(&shell, &view.id, &csv, None).expect("open");
    add(&mut text, "session", "DashSession", &session);
    let id = &session.session_id;
    add(&mut text, "fullDashboard", "Dashboard", &full_dashboard());
    let state = dash_set(&shell, id, full_dashboard()).expect("set");
    add(&mut text, "state", "DashState", &state);
    add(
        &mut text,
        "columns",
        "Problems",
        &dash_columns(&shell, id).expect("columns"),
    );
    add(
        &mut text,
        "evaluation",
        "Evaluation",
        &dash_refresh(&shell, id).expect("refresh"),
    );
    let mut missing = full_dashboard();
    missing.tiles[0].column = Some("cost".into());
    dash_set(&shell, id, missing).expect("missing");
    add(
        &mut text,
        "blocked",
        "Evaluation",
        &dash_refresh(&shell, id).expect("refresh"),
    );
    let saved = dash_save(&shell, id).expect("save");
    add(&mut text, "saved", "SavedFile", &saved);
    add(
        &mut text,
        "reread",
        "Reread",
        &dash_reread(&shell, id).expect("reread"),
    );
    dash_close(&shell, id).expect("close");
    add(
        &mut text,
        "openedSaved",
        "DashSession",
        &dash_open_saved(&shell, &view.id, &saved.id).expect("open saved"),
    );
    if let Some(path) = std::env::var_os("KH_CONTRACT_OUT") {
        let path = path
            .to_string_lossy()
            .replace(".gen.ts", ".dashboards.gen.ts");
        let head = "import type { DashFiles, DashSession, DashState, Dashboard, Evaluation, Problems, Reread } \
from \"./src/screens/dashboards/types.js\";\nimport type { SavedFile } from \"./src/types.js\";\n";
        fs::write(path, format!("{head}{text}")).expect("write contract samples");
    }
    assert!(text.contains("export const blocked"));
}
