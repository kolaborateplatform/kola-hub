use std::fs;

use kh_store::{FileId, ProjectId};

use super::*;
use crate::projects::tests::shell_with_project;

const SALES: &str = "date,market,amount\n2026-01-05,Owino,100\n2026-01-20,Kisenyi,50\n\
2026-02-01,Owino,25.5\n2026-02-02,Owino,abc\n";

struct Setup {
    _data: tempfile::TempDir,
    folder: tempfile::TempDir,
    shell: Shell,
    project: ProjectId,
}

fn setup() -> Setup {
    let (data, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("sales.csv"), SALES).expect("csv");
    Setup {
        _data: data,
        folder,
        shell,
        project: view.id,
    }
}

fn table_id(s: &Setup, name: &str) -> FileId {
    let files = dash_files(&s.shell, &s.project).expect("files");
    files
        .tables
        .iter()
        .find(|f| f.name == name)
        .expect("listed")
        .id
        .clone()
}

fn open_sales(s: &Setup) -> DashSession {
    let id = table_id(s, "sales.csv");
    dash_open_source(&s.shell, &s.project, &id, None).expect("open")
}

fn json_of(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("json")
}

fn with_total(mut d: Dashboard) -> Dashboard {
    d.tiles.push(kh_dash::Tile {
        title: "Total".into(),
        aggregate: kh_dash::Aggregate::Sum,
        column: Some("amount".into()),
    });
    d
}

#[test]
fn lists_tables_and_dashboards_without_paths() {
    let s = setup();
    fs::write(s.folder.path().join("a.XLSX"), "x").expect("x");
    fs::write(s.folder.path().join("v.khdash"), "{}").expect("d");
    fs::write(s.folder.path().join("notes.txt"), "n").expect("t");
    fs::write(s.folder.path().join(".hidden.csv"), "n").expect("h");
    let files = dash_files(&s.shell, &s.project).expect("files");
    let tables: Vec<_> = files
        .tables
        .iter()
        .map(|f| (f.name.as_str(), f.kind))
        .collect();
    assert_eq!(
        tables,
        [("a.XLSX", TableKind::Xlsx), ("sales.csv", TableKind::Csv)]
    );
    assert_eq!(files.dashboards.len(), 1);
    let text = json_of(&files);
    assert!(
        !text.contains(&*s.folder.path().to_string_lossy()),
        "{text}"
    );
}

#[test]
fn a_csv_source_refreshes_to_the_hand_totals() {
    let s = setup();
    let session = open_sales(&s);
    assert_eq!(session.row_count, 4);
    assert_eq!(session.columns, ["date", "market", "amount"]);
    assert_eq!(session.state.dashboard.name, "sales");
    let state = dash_set(
        &s.shell,
        &session.session_id,
        with_total(session.state.dashboard),
    )
    .expect("set");
    assert!(state.unsaved && state.problems.is_empty());
    let result = dash_refresh(&s.shell, &session.session_id).expect("refresh");
    assert_eq!(result.tiles[0].value, Some(175.5));
    assert_eq!(result.tiles[0].skipped.not_numbers, 1);
    assert!(!json_of(&result).contains(&*s.folder.path().to_string_lossy()));
}

#[test]
fn missing_columns_are_reported_not_guessed() {
    let s = setup();
    let session = open_sales(&s);
    let mut d = with_total(session.state.dashboard);
    d.tiles[0].column = Some("cost".into());
    let state = dash_set(&s.shell, &session.session_id, d).expect("set");
    assert_eq!(state.problems.missing, ["cost"]);
    let report = dash_columns(&s.shell, &session.session_id).expect("columns");
    assert_eq!(report.missing, ["cost"]);
    let result = dash_refresh(&s.shell, &session.session_id).expect("refresh");
    assert_eq!(result.tiles[0].value, None);
    assert!(result.tiles[0].blocked.is_some());
}

#[test]
fn saving_makes_a_new_file_then_versions_and_never_replaces() {
    let s = setup();
    let session = open_sales(&s);
    let id = &session.session_id;
    dash_set(&s.shell, id, with_total(session.state.dashboard)).expect("set");
    let first = dash_save(&s.shell, id).expect("first");
    assert_eq!(first.name, "sales.khdash");
    let before = fs::read(s.folder.path().join("sales.khdash")).expect("read");
    let second = dash_save(&s.shell, id).expect("second");
    let third = dash_save(&s.shell, id).expect("third");
    assert_eq!(second.name, "sales (saved).khdash");
    assert_eq!(third.name, "sales (saved 2).khdash");
    assert_eq!(
        fs::read(s.folder.path().join("sales.khdash")).expect("read"),
        before
    );
    assert!(!dash_state(&s.shell, id).expect("state").unsaved);
    assert!(!json_of(&first).contains(&*s.folder.path().to_string_lossy()));
}

#[test]
fn a_taken_name_is_numbered_not_replaced() {
    let s = setup();
    fs::write(s.folder.path().join("Weekly.khdash"), "someone else's").expect("taken");
    let session = open_sales(&s);
    dash_new(&s.shell, &session.session_id, "Weekly").expect("new");
    let saved = dash_save(&s.shell, &session.session_id).expect("save");
    assert_eq!(saved.name, "Weekly 2.khdash");
    let kept = fs::read_to_string(s.folder.path().join("Weekly.khdash")).expect("read");
    assert_eq!(kept, "someone else's");
}

#[test]
fn hostile_dashboard_names_stay_inside_the_folder() {
    let s = setup();
    let session = open_sales(&s);
    dash_new(&s.shell, &session.session_id, "../../evil: *?").expect("new");
    let saved = dash_save(&s.shell, &session.session_id).expect("save");
    assert!(
        !saved.name.contains(['/', '\\', ':', '*', '?']),
        "{}",
        saved.name
    );
    assert!(s.folder.path().join(&saved.name).exists());
}

#[test]
fn a_saved_dashboard_opens_again_on_another_source() {
    let s = setup();
    let first = open_sales(&s);
    dash_set(
        &s.shell,
        &first.session_id,
        with_total(first.state.dashboard),
    )
    .expect("set");
    let saved = dash_save(&s.shell, &first.session_id).expect("save");
    fs::write(s.folder.path().join("other.csv"), "x\n1\n").expect("other");
    let other =
        dash_open_source(&s.shell, &s.project, &table_id(&s, "other.csv"), None).expect("open");
    let state = dash_load(&s.shell, &other.session_id, &saved.id).expect("load");
    assert!(!state.unsaved);
    assert_eq!(state.file.expect("file").name, "sales.khdash");
    assert_eq!(state.problems.missing, ["amount"]);
}

#[test]
fn files_that_are_not_dashboards_or_are_damaged_are_refused() {
    let s = setup();
    let session = open_sales(&s);
    let csv = table_id(&s, "sales.csv");
    let err = dash_load(&s.shell, &session.session_id, &csv).expect_err("csv");
    assert_eq!(err.code, "not-a-dashboard");
    fs::write(s.folder.path().join("bad.khdash"), "not json").expect("bad");
    fs::write(
        s.folder.path().join("new.khdash"),
        r#"{"version":999,"name":"x"}"#,
    )
    .expect("new");
    let files = dash_files(&s.shell, &s.project).expect("files");
    let load = |name: &str| {
        let id = files
            .dashboards
            .iter()
            .find(|f| f.name == name)
            .expect("f")
            .id
            .clone();
        dash_load(&s.shell, &session.session_id, &id)
            .expect_err(name)
            .code
    };
    assert_eq!(load("bad.khdash"), "dashboard-unreadable");
    assert_eq!(load("new.khdash"), "newer-version");
}

#[test]
fn too_many_open_and_closing_frees_a_place() {
    let s = setup();
    let ids: Vec<_> = (0..MAX_DASH_SESSIONS)
        .map(|_| open_sales(&s).session_id)
        .collect();
    let id = table_id(&s, "sales.csv");
    let err = dash_open_source(&s.shell, &s.project, &id, None).expect_err("full");
    assert_eq!(err.code, "too-many-dashboards");
    dash_close(&s.shell, &ids[0]).expect("close");
    dash_close(&s.shell, &ids[0]).expect("close twice");
    assert!(dash_open_source(&s.shell, &s.project, &id, None).is_ok());
    assert_eq!(
        dash_refresh(&s.shell, &ids[0]).expect_err("gone").code,
        "not-found"
    );
}

#[test]
fn a_foreign_file_id_and_a_non_table_are_refused() {
    let s = setup();
    fs::write(s.folder.path().join("notes.txt"), "n").expect("t");
    let other = tempfile::tempdir().expect("other");
    let other_view =
        crate::projects::project_open_folder(&s.shell, other.path()).expect("other project");
    let id = table_id(&s, "sales.csv");
    let err = dash_open_source(&s.shell, &other_view.id, &id, None).expect_err("foreign");
    assert_eq!(err.code, "not-found");
    let notes = s
        .shell
        .project(&s.project)
        .expect("p")
        .register_file("notes.txt")
        .expect("r");
    let err = dash_open_source(&s.shell, &s.project, &notes, None).expect_err("txt");
    assert_eq!(err.code, "not-a-table");
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

/// A zip with every part stored as it is, so the test needs no zip crate.
fn stored_zip(parts: &[(&str, &str)]) -> Vec<u8> {
    let (mut body, mut central) = (Vec::new(), Vec::new());
    for (name, text) in parts {
        let offset = body.len() as u32;
        let (crc, len, n) = (crc32(text.as_bytes()), text.len() as u32, name.len() as u16);
        let mut head = vec![0x50, 0x4b, 0x03, 0x04, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        for v in [crc, len, len] {
            head.extend(v.to_le_bytes());
        }
        head.extend(n.to_le_bytes());
        head.extend([0, 0]);
        body.extend(&head);
        body.extend(name.as_bytes());
        body.extend(text.as_bytes());
        let mut entry = vec![0x50, 0x4b, 0x01, 0x02, 20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        for v in [crc, len, len] {
            entry.extend(v.to_le_bytes());
        }
        entry.extend(n.to_le_bytes());
        entry.extend([0; 12]);
        entry.extend(offset.to_le_bytes());
        central.extend(entry);
        central.extend(name.as_bytes());
    }
    let start = body.len() as u32;
    let count = parts.len() as u16;
    let mut out = body;
    out.extend(&central);
    out.extend([0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0]);
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    out
}

fn workbook() -> Vec<u8> {
    let ns = "http://schemas.openxmlformats.org/";
    let rel = format!("{ns}officeDocument/2006/relationships");
    let wb = format!(
        r#"<workbook xmlns="{ns}spreadsheetml/2006/main" xmlns:r="{rel}"><sheets><sheet name="Stock" sheetId="1" r:id="rId1"/><sheet name="Other" sheetId="2" r:id="rId2"/></sheets></workbook>"#
    );
    let rels = format!(
        r#"<Relationships xmlns="{ns}package/2006/relationships"><Relationship Id="rId1" Type="{rel}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{rel}/worksheet" Target="worksheets/sheet2.xml"/></Relationships>"#
    );
    let root = format!(
        r#"<Relationships xmlns="{ns}package/2006/relationships"><Relationship Id="rId1" Type="{rel}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
    );
    let types = format!(
        r#"<Types xmlns="{ns}package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#
    );
    let sheet = |rows: &str| {
        format!(
            r#"<worksheet xmlns="{ns}spreadsheetml/2006/main"><sheetData>{rows}</sheetData></worksheet>"#
        )
    };
    let text = |r: &str, t: &str| format!(r#"<c r="{r}" t="inlineStr"><is><t>{t}</t></is></c>"#);
    let first = sheet(&format!(
        r#"<row r="1">{}{}</row><row r="2">{}<c r="B2"><v>40</v></c></row><row r="3">{}<c r="B3"><v>2.5</v></c></row>"#,
        text("A1", "item"),
        text("B1", "price"),
        text("A2", "beans"),
        text("A3", "maize"),
    ));
    let second = sheet(&format!(
        r#"<row r="1">{}</row><row r="2"><c r="A2"><v>1</v></c></row>"#,
        text("A1", "z")
    ));
    stored_zip(&[
        ("[Content_Types].xml", &types),
        ("_rels/.rels", &root),
        ("xl/workbook.xml", &wb),
        ("xl/_rels/workbook.xml.rels", &rels),
        ("xl/worksheets/sheet1.xml", &first),
        ("xl/worksheets/sheet2.xml", &second),
    ])
}

#[test]
fn an_excel_sheet_is_chosen_by_name() {
    let s = setup();
    fs::write(s.folder.path().join("stock.xlsx"), workbook()).expect("xlsx");
    let id = table_id(&s, "stock.xlsx");
    assert_eq!(
        dash_sheets(&s.shell, &s.project, &id).expect("sheets"),
        ["Stock", "Other"]
    );
    let csv = table_id(&s, "sales.csv");
    assert!(
        dash_sheets(&s.shell, &s.project, &csv)
            .expect("csv")
            .is_empty()
    );
    let first = dash_open_source(&s.shell, &s.project, &id, None).expect("first");
    assert_eq!(first.sheet.as_deref(), Some("Stock"));
    assert_eq!(first.columns, ["item", "price"]);
    let other = dash_open_source(&s.shell, &s.project, &id, Some("Other")).expect("other");
    assert_eq!(other.columns, ["z"]);
    let err = dash_open_source(&s.shell, &s.project, &id, Some("Nope")).expect_err("no sheet");
    assert_eq!(err.code, "cannot-open");
    assert!(!json_of(&first).contains(&*s.folder.path().to_string_lossy()));
}

#[test]
fn a_broken_excel_file_is_refused_with_a_plain_message() {
    let s = setup();
    fs::write(s.folder.path().join("bad.xlsx"), "not a zip").expect("bad");
    let id = table_id(&s, "bad.xlsx");
    let err = dash_open_source(&s.shell, &s.project, &id, None).expect_err("bad");
    assert_eq!(err.code, "cannot-open");
    assert!(!err.message.contains(&*s.folder.path().to_string_lossy()));
}

#[test]
fn unsaved_work_comes_back_when_the_table_is_closed_and_opened_again() {
    let s = setup();
    let first = open_sales(&s);
    assert!(!first.recovered);
    let edited = with_total(first.state.dashboard.clone());
    let state = dash_set(&s.shell, &first.session_id, edited).expect("set");
    assert!(state.unsaved && !state.journal_failed);
    dash_close(&s.shell, &first.session_id).expect("close");

    let again = open_sales(&s);
    assert!(again.recovered);
    assert!(again.state.unsaved);
    assert_eq!(again.state.dashboard.tiles.len(), 1);

    // Saving makes the safety copy unnecessary.
    dash_save(&s.shell, &again.session_id).expect("save");
    dash_close(&s.shell, &again.session_id).expect("close");
    assert!(!open_sales(&s).recovered);
}

#[test]
fn a_new_dashboard_is_kept_too_and_a_loaded_one_clears_the_copy() {
    let s = setup();
    let first = open_sales(&s);
    dash_save(&s.shell, &first.session_id).expect("save");
    let saved = dash_files(&s.shell, &s.project).expect("files").dashboards[0]
        .id
        .clone();
    dash_new(&s.shell, &first.session_id, "Fresh").expect("new");
    dash_close(&s.shell, &first.session_id).expect("close");
    let back = open_sales(&s);
    assert!(back.recovered);
    assert_eq!(back.state.dashboard.name, "Fresh");
    dash_load(&s.shell, &back.session_id, &saved).expect("load");
    dash_close(&s.shell, &back.session_id).expect("close");
    assert!(!open_sales(&s).recovered);
}

#[test]
fn a_damaged_or_foreign_safety_copy_is_ignored_and_a_failed_write_is_reported() {
    let s = setup();
    let first = open_sales(&s);
    let dir = s
        .folder
        .path()
        .join(kh_store::names::WORK_DIR)
        .join("dashboards-journal");
    dash_set(
        &s.shell,
        &first.session_id,
        with_total(first.state.dashboard.clone()),
    )
    .expect("set");
    dash_close(&s.shell, &first.session_id).expect("close");
    let copy = fs::read_dir(&dir)
        .expect("dir")
        .next()
        .expect("one")
        .expect("entry")
        .path();
    fs::write(&copy, "not json").expect("damage");
    assert!(!open_sales(&s).recovered);
    // A file where the folder should be: the edit stands, and the screen is told.
    let open = open_sales(&s);
    fs::remove_dir_all(&dir).expect("remove");
    fs::write(&dir, b"in the way").expect("block");
    let state = dash_set(
        &s.shell,
        &open.session_id,
        with_total(open.state.dashboard.clone()),
    )
    .expect("set");
    assert!(state.unsaved && state.journal_failed);
}

#[test]
fn a_file_over_the_table_limit_is_refused_before_it_is_read() {
    let s = setup();
    let big = fs::File::create(s.folder.path().join("huge.csv")).expect("create");
    big.set_len(source::TABLE_LIMIT_BYTES as u64 + 1)
        .expect("sparse");
    let id = table_id(&s, "huge.csv");
    let err = dash_open_source(&s.shell, &s.project, &id, None).expect_err("big");
    assert_eq!(err.code, "too-big-for-dashboards");
    assert!(err.message.contains("Clean"));
    assert_eq!(s.shell.dashboards.len(), 0);
}

#[test]
fn open_tables_draw_on_the_shared_memory_budget() {
    let s = setup();
    let ledger = s.shell.memory();
    ledger.set_budget(1);
    let id = table_id(&s, "sales.csv");
    let err = dash_open_source(&s.shell, &s.project, &id, None).expect_err("no room");
    assert_eq!(err.code, "too-much-memory");
    assert_eq!(ledger.used(), 0);
    ledger.set_budget(crate::shell::SESSION_MEMORY_BYTES);
    let open = open_sales(&s);
    assert!(ledger.used() > 0);
    dash_close(&s.shell, &open.session_id).expect("close");
    assert_eq!(ledger.used(), 0);
}

fn save_sales_dashboard(s: &Setup) -> (DashSession, FileId) {
    let open = open_sales(s);
    dash_set(
        &s.shell,
        &open.session_id,
        with_total(open.state.dashboard.clone()),
    )
    .expect("set");
    let saved = dash_save(&s.shell, &open.session_id).expect("save");
    (open, saved.id)
}

#[test]
fn a_saved_dashboard_opens_with_its_source_and_reads_it_again() {
    let s = setup();
    let (open, saved) = save_sales_dashboard(&s);
    dash_close(&s.shell, &open.session_id).expect("close");

    let back = dash_open_saved(&s.shell, &s.project, &saved).expect("open saved");
    assert_eq!(back.source_name, "sales.csv");
    assert_eq!(back.state.dashboard.tiles.len(), 1);
    assert_eq!(back.state.file.as_ref().map(|f| &f.id), Some(&saved));
    assert!(!back.state.unsaved);
    assert!(!json_of(&back).contains(&*s.folder.path().to_string_lossy()));

    let same = dash_reread(&s.shell, &back.session_id).expect("reread");
    assert!(same.reread && same.problem.is_none());
    assert_eq!(same.row_count, 4);

    // Next week's copy has more rows and lost a column.
    fs::write(
        s.folder.path().join("sales.csv"),
        "date,market,total\n2026-03-01,Owino,1\n",
    )
    .expect("replace");
    let changed = dash_reread(&s.shell, &back.session_id).expect("reread");
    assert!(changed.reread);
    assert_eq!(changed.row_count, 1);
    assert_eq!(changed.state.problems.missing, ["amount"]);

    fs::remove_file(s.folder.path().join("sales.csv")).expect("remove");
    let gone = dash_reread(&s.shell, &back.session_id).expect("reread");
    assert!(!gone.reread && gone.problem.is_some());
    assert_eq!(gone.row_count, 1);
}

#[test]
fn opening_a_saved_dashboard_never_deletes_the_unsaved_one_kept_for_the_table() {
    let s = setup();
    let (open, saved) = save_sales_dashboard(&s);
    dash_new(&s.shell, &open.session_id, "Unsaved plan").expect("new");
    dash_close(&s.shell, &open.session_id).expect("close");
    let err = dash_open_saved(&s.shell, &s.project, &saved).expect_err("refused");
    assert_eq!(err.code, "unsaved-dashboard");
    assert_eq!(s.shell.dashboards.len(), 0);
    let back = open_sales(&s);
    assert!(back.recovered);
    assert_eq!(back.state.dashboard.name, "Unsaved plan");
}

#[test]
fn a_saved_dashboard_without_a_note_or_a_table_says_so() {
    let s = setup();
    let (open, saved) = save_sales_dashboard(&s);
    dash_close(&s.shell, &open.session_id).expect("close");
    let note = s
        .folder
        .path()
        .join(kh_store::names::WORK_DIR)
        .join("dashboard-sources")
        .join(format!("{}.json", saved.as_str()));
    assert!(note.is_file());

    let csv = table_id(&s, "sales.csv");
    fs::remove_file(s.folder.path().join("sales.csv")).expect("remove");
    let err = dash_open_saved(&s.shell, &s.project, &saved).expect_err("gone");
    assert_eq!(err.code, "source-missing");
    assert_eq!(s.shell.dashboards.len(), 0);

    fs::remove_file(&note).expect("remove note");
    let err = dash_open_saved(&s.shell, &s.project, &saved).expect_err("unknown");
    assert_eq!(err.code, "source-unknown");

    let err = dash_open_saved(&s.shell, &s.project, &csv).expect_err("not a dashboard");
    assert_eq!(err.code, "not-a-dashboard");
}

#[test]
fn the_state_names_the_version_saved_last() {
    let s = setup();
    let session = open_sales(&s);
    dash_save(&s.shell, &session.session_id).expect("first save");
    dash_set(
        &s.shell,
        &session.session_id,
        with_total(session.state.dashboard),
    )
    .expect("set");
    let second = dash_save(&s.shell, &session.session_id).expect("second save");
    let state = dash_state(&s.shell, &session.session_id).expect("state");
    assert_ne!(second.name, "sales.khdash");
    assert_eq!(state.file.expect("file").name, second.name);
}

fn sheet_cells(path: &std::path::Path, sheet: &str) -> Vec<(u32, u32, kh_formats::XlsxValue)> {
    let file = fs::File::open(path).expect("open");
    let mut book = kh_formats::XlsxBook::open(
        std::io::BufReader::new(file),
        kh_formats::XlsxLimits::default(),
    )
    .expect("book");
    book.read_sheet(sheet)
        .expect("sheet")
        .cells
        .into_iter()
        .map(|c| (c.row, c.column, c.value))
        .collect()
}

fn text_at(cells: &[(u32, u32, kh_formats::XlsxValue)], row: u32, col: u32) -> String {
    cells
        .iter()
        .find(|c| c.0 == row && c.1 == col)
        .map(|c| c.2.to_text())
        .unwrap_or_default()
}

fn export_dashboard(d: Dashboard) -> Dashboard {
    let mut d = with_total(d);
    d.tiles.push(kh_dash::Tile {
        title: "Rows".into(),
        aggregate: kh_dash::Aggregate::Count,
        column: None,
    });
    let measure = Some(kh_dash::Measure {
        aggregate: kh_dash::Aggregate::Sum,
        column: Some("amount".into()),
    });
    let group = |column: &str, by| {
        Some(kh_dash::Group {
            column: column.into(),
            by,
            order: kh_dash::Order::Label,
        })
    };
    d.charts.push(kh_dash::Chart {
        title: "By market".into(),
        kind: kh_dash::ChartKind::Bar,
        group: group("market", kh_dash::GroupBy::Value),
        measure: measure.clone(),
        stack: None,
        x: None,
        y: None,
    });
    d.charts.push(kh_dash::Chart {
        title: "By month".into(),
        kind: kh_dash::ChartKind::Line,
        group: group("date", kh_dash::GroupBy::Month),
        measure,
        stack: None,
        x: None,
        y: None,
    });
    d
}

#[test]
fn excel_export_holds_the_hand_totals_and_native_charts_in_a_new_file() {
    let s = setup();
    let session = open_sales(&s);
    let id = &session.session_id;
    dash_set(&s.shell, id, export_dashboard(session.state.dashboard)).expect("set");
    let first = dash_export_xlsx(&s.shell, id).expect("export");
    let second = dash_export_xlsx(&s.shell, id).expect("again");
    assert_eq!(
        (first.name.as_str(), second.name.as_str()),
        ("sales.xlsx", "sales 2.xlsx")
    );
    assert!(!json_of(&first).contains(&*s.folder.path().to_string_lossy()));
    let path = s.folder.path().join(&first.name);

    let summary = sheet_cells(&path, "Summary");
    assert_eq!(text_at(&summary, 2, 1), "4");
    assert_eq!(text_at(&summary, 6, 0), "Total");
    assert_eq!(text_at(&summary, 6, 1), "175.5");
    assert_eq!(text_at(&summary, 6, 3), "1 non-number skipped");
    assert_eq!(text_at(&summary, 7, 1), "4");

    let market = sheet_cells(&path, "By market");
    assert_eq!(text_at(&market, 1, 0), "Kisenyi");
    assert_eq!(text_at(&market, 1, 1), "50");
    assert_eq!(text_at(&market, 2, 0), "Owino");
    assert_eq!(text_at(&market, 2, 1), "125.5");
    assert!(text_at(&market, 5, 0).contains("1 non-number skipped"));
    let month = sheet_cells(&path, "By month");
    assert_eq!(text_at(&month, 1, 1), "150");
    assert_eq!(text_at(&month, 2, 1), "25.5");

    let bytes = fs::read(&path).expect("bytes");
    let chart_parts = bytes
        .windows(b"xl/charts/chart".len())
        .filter(|w| *w == b"xl/charts/chart")
        .count();
    assert!(chart_parts >= 2, "{chart_parts}");
    assert!(
        fs::read(s.folder.path().join("sales.csv")).expect("csv") == SALES.as_bytes(),
        "source untouched"
    );
}

#[test]
fn excel_export_keeps_formula_looking_text_as_text_and_names_combined_groups() {
    let (data, folder, shell, view) = shell_with_project();
    let mut csv = String::from("date,market,amount\n");
    csv.push_str("2026-01-01,=1+1,5\n");
    for n in 0..520 {
        csv.push_str(&format!("2026-01-02,m{n:03},1\n"));
    }
    fs::write(folder.path().join("wide.csv"), csv).expect("csv");
    let files = dash_files(&shell, &view.id).expect("files");
    let table = files.tables[0].id.clone();
    let session = dash_open_source(&shell, &view.id, &table, None).expect("open");
    let mut d = export_dashboard(session.state.dashboard);
    d.charts.truncate(1);
    d.charts[0].group.as_mut().expect("group").order = kh_dash::Order::Largest;
    dash_set(&shell, &session.session_id, d).expect("set");
    let saved = dash_export_xlsx(&shell, &session.session_id).expect("export");
    let sheet = sheet_cells(&folder.path().join(&saved.name), "By market");
    assert_eq!(text_at(&sheet, 1, 0), "=1+1");
    assert!(matches!(
        sheet.iter().find(|c| c.0 == 1 && c.1 == 0).map(|c| &c.2),
        Some(kh_formats::XlsxValue::Text(_))
    ));
    let notes: Vec<String> = sheet.iter().map(|c| c.2.to_text()).collect();
    assert!(
        notes
            .iter()
            .any(|n| n.contains("smaller groups combined into one row called Other")),
        "{notes:?}"
    );
    drop(data);
}
