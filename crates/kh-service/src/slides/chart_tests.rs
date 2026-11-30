use std::fs;

use kh_dash::{
    Aggregate, Chart, ChartKind, DEFINITION_VERSION, Dashboard, Group, GroupBy, Measure, Order,
};
use kh_slides::Layout;
use kh_store::{FileId, ProjectId};

use super::*;
use crate::dashboards::{dash_files, dash_open_saved, dash_open_source, dash_save, dash_set};
use crate::projects::tests::shell_with_project;
use crate::slides::{slides_create, slides_open, slides_state};

fn bar(title: &str, column: &str) -> Chart {
    Chart {
        title: title.to_owned(),
        kind: ChartKind::Bar,
        group: Some(Group {
            column: column.to_owned(),
            by: GroupBy::Value,
            order: Order::Label,
        }),
        measure: Some(Measure {
            aggregate: Aggregate::Sum,
            column: Some("amount".to_owned()),
        }),
        stack: None,
        x: None,
        y: None,
    }
}

struct Setup {
    _data: tempfile::TempDir,
    _folder: tempfile::TempDir,
    shell: Shell,
    project: ProjectId,
    dashboard: FileId,
    session: String,
}

fn setup(markets: usize) -> Setup {
    let (data, folder, shell, view) = shell_with_project();
    let mut csv = String::from("market,region,amount\n");
    for i in 0..markets {
        csv.push_str(&format!("Market {i:02},North,{}\n", i + 1));
    }
    fs::write(folder.path().join("sales.csv"), csv).expect("csv");
    let files = dash_files(&shell, &view.id).expect("files");
    let table = files.tables[0].id.clone();
    let open = dash_open_source(&shell, &view.id, &table, None).expect("open");
    let mut dashboard = Dashboard {
        version: DEFINITION_VERSION,
        name: "Sales".to_owned(),
        tiles: Vec::new(),
        filters: Vec::new(),
        charts: vec![
            bar("Sales by market", "market"),
            bar("By missing", "nothing"),
        ],
    };
    dashboard.charts[1].group.as_mut().expect("group").column = "absent".to_owned();
    dash_set(&shell, &open.session_id, dashboard).expect("set");
    let saved = dash_save(&shell, &open.session_id).expect("save");
    crate::dashboards::dash_close(&shell, &open.session_id).expect("close");
    let made = slides_create(&shell, &view.id, "Report").expect("deck");
    let session = slides_open(&shell, &view.id, &made.id)
        .expect("deck open")
        .session_id;
    Setup {
        _data: data,
        _folder: folder,
        shell,
        project: view.id,
        dashboard: saved.id,
        session,
    }
}

#[test]
fn a_chart_becomes_a_table_slide_in_one_undoable_step() {
    let s = setup(3);
    let charts = slides_dashboard_charts(&s.shell, &s.project, &s.dashboard).expect("charts");
    assert_eq!(charts.len(), 2);
    assert!(charts[0].usable && !charts[1].usable);
    assert_eq!(charts[0].title, "Sales by market");

    let added =
        slides_add_chart(&s.shell, &s.session, &s.project, &s.dashboard, 0, 0).expect("add");
    assert!(added.notice.is_none());
    let slide = &added.state.slides[1].slide;
    assert_eq!(slide.layout, Layout::Table);
    assert_eq!(slide.title, "Sales by market");
    assert_eq!(slide.table[0][0], "Group");
    assert_eq!(slide.table.len(), 4);
    assert_eq!(slide.table[1][0], "Market 00");
    assert_eq!(slide.table[3][1], "3");
    assert_eq!(
        slides_state(&s.shell, &s.session)
            .expect("state")
            .slides
            .len(),
        2
    );
    let undone = crate::slides::slides_undo(&s.shell, &s.session).expect("undo");
    assert_eq!(undone.slides.len(), 1);
}

#[test]
fn a_long_chart_is_cut_to_the_slide_limit_and_says_so() {
    let s = setup(40);
    let added =
        slides_add_chart(&s.shell, &s.session, &s.project, &s.dashboard, 0, 0).expect("add");
    assert_eq!(
        added.state.slides[1].slide.table.len(),
        kh_slides::MAX_TABLE_ROWS
    );
    assert!(added.notice.is_some());
    assert_eq!(
        s.shell.dashboards.len(),
        0,
        "the dashboard session is closed again"
    );
}

#[test]
fn unsaved_work_on_the_dashboard_is_neither_used_nor_lost() {
    let s = setup(3);
    let open = dash_open_saved(&s.shell, &s.project, &s.dashboard).expect("open");
    let mut changed = open.state.dashboard.clone();
    changed.charts[0].title = "Not saved yet".to_owned();
    dash_set(&s.shell, &open.session_id, changed).expect("set");
    crate::dashboards::dash_close(&s.shell, &open.session_id).expect("close");

    let added =
        slides_add_chart(&s.shell, &s.session, &s.project, &s.dashboard, 0, 0).expect("add");
    assert_eq!(added.state.slides[1].slide.title, "Sales by market");

    let again = dash_open_saved(&s.shell, &s.project, &s.dashboard).expect("again");
    assert!(again.recovered);
    assert_eq!(again.state.dashboard.charts[0].title, "Not saved yet");
}

#[test]
fn a_chart_without_numbers_or_a_wrong_number_is_refused_plainly() {
    let s = setup(3);
    let empty =
        slides_add_chart(&s.shell, &s.session, &s.project, &s.dashboard, 1, 0).expect_err("empty");
    assert_eq!(empty.code, "chart-empty");
    let none =
        slides_add_chart(&s.shell, &s.session, &s.project, &s.dashboard, 9, 0).expect_err("none");
    assert_eq!(none.code, "not-found");
    let late = slides_add_chart(&s.shell, &s.session, &s.project, &s.dashboard, 0, 9).expect("end");
    assert_eq!(late.state.slides.len(), 2);
}
