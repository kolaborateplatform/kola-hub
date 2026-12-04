//! Writes real Sheets results as TypeScript, so the compiler can compare them with
//! `ui/src/screens/sheets/types.ts`. `scripts/check-contract.sh` type checks the file.

use std::fmt::Write as _;
use std::fs;

use kh_sheets::{Axis, NumberFormat, Range};
use serde::Serialize;

use super::tests::sample_xlsx;
use super::*;
use crate::projects::tests::shell_with_project;

fn add(out: &mut String, name: &str, ty: &str, value: &impl Serialize) {
    let json = serde_json::to_string(value).expect("json");
    writeln!(out, "export const {name}: {ty} = {json};").expect("write");
}

fn find_options() -> FindOptions {
    FindOptions {
        match_case: false,
        whole_cell: false,
        formulas: false,
    }
}

#[test]
fn sheets_results_can_be_written_as_typescript() {
    let (_data, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("book.xlsx"), sample_xlsx()).expect("book");
    fs::write(folder.path().join("a.csv"), "x,y\n1,2\n").expect("csv");
    let mut text = String::new();
    let files = sheets_files(&shell, &view.id).expect("files");
    add(&mut text, "files", "SheetFile[]", &files);
    let book = files.iter().find(|f| f.name == "book.xlsx").expect("book");
    let session = sheets_open(&shell, &view.id, &book.id).expect("open");
    let id = session.session_id.clone();
    add(&mut text, "session", "SheetsSession", &session);
    let window = sheets_window(&shell, &id, 0, 0, 0, 5, 3).expect("window");
    add(&mut text, "window", "WindowView", &window);
    let all = Range {
        col0: 0,
        row0: 0,
        col1: 1,
        row1: 3,
    };
    let block = sheets_copy(&shell, &id, 0, all).expect("copy");
    add(&mut text, "block", "Block", &block);
    let formats = [
        NumberFormat::General,
        NumberFormat::Number {
            decimals: 2,
            thousands: true,
        },
        NumberFormat::Percent { decimals: 1 },
        NumberFormat::Currency {
            code: "UGX".to_owned(),
            decimals: 0,
        },
        NumberFormat::Date,
    ];
    add(&mut text, "formats", "NumberFormat[]", &formats);
    for (i, format) in formats.into_iter().enumerate() {
        let state = sheets_set_format(&shell, &id, 0, Range::cell(1, i as u32), format).expect("f");
        if i == 0 {
            add(&mut text, "state", "SheetsState", &state);
        }
    }
    let window = sheets_window(&shell, &id, 0, 0, 0, 5, 3).expect("window");
    add(&mut text, "formatted", "WindowView", &window);
    sheets_paste(&shell, &id, 0, 3, 0, block).expect("paste");
    sheets_insert(&shell, &id, 0, Axis::Row, 0, 1).expect("insert");
    sheets_set_cell(&shell, &id, 1, 0, 0, "=1/0").expect("error cell");
    let window = sheets_window(&shell, &id, 1, 0, 0, 1, 2).expect("window");
    add(&mut text, "errors", "WindowView", &window);
    let replaced = sheets_replace(&shell, &id, 0, None, "1", "2", find_options()).expect("replace");
    add(&mut text, "replaced", "SheetsReplaced", &replaced);
    sheets_sort(
        &shell,
        &id,
        0,
        Range {
            col0: 0,
            row0: 0,
            col1: 1,
            row1: 3,
        },
        0,
        false,
        true,
    )
    .or_else(|e| {
        if e.code == "sort-changes-formulas" {
            sheets_state(&shell, &id)
        } else {
            Err(e)
        }
    })
    .expect("sort");
    let saved = sheets_save_xlsx(&shell, &id).expect("save");
    add(&mut text, "saved", "SheetsSaved", &saved);
    let _ = sheets_add_chart(
        &shell,
        &id,
        0,
        SheetChartKind::Bar,
        Range {
            col0: 0,
            row0: 1,
            col1: 1,
            row1: 4,
        },
        true,
        "Sales",
    );
    let charts = sheets_charts(&shell, &id, 0).expect("charts");
    add(&mut text, "charts", "SheetChartData[]", &charts);
    let saved = sheets_save_csv(&shell, &id, 0).expect("csv");
    add(&mut text, "savedCsv", "SheetsSaved", &saved);
    if let Some(path) = std::env::var_os("KH_CONTRACT_OUT") {
        let path = path.to_string_lossy().replace(".gen.ts", ".sheets.gen.ts");
        let head = "import type { Block, NumberFormat, SheetChartData, SheetFile, SheetsReplaced, SheetsSaved, SheetsSession, SheetsState, WindowView } \
from \"./src/screens/sheets/types.js\";\n";
        fs::write(path, format!("{head}{text}")).expect("write contract samples");
    }
    assert!(text.contains("export const savedCsv"));
}
