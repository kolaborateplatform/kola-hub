//! Clean on Excel files, typed fixes as steps, reader notices and the memory budget.
//! Workbooks are built here from invented rows, so no binary fixtures are committed.

use std::fmt::Write as _;
use std::fs;
use std::io::{Cursor, Write};

use kh_formats::{CsvLimits, read_csv};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;
use crate::projects::{files_list, tests::shell_with_project};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/");
const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/></Types>"#;
const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="1"><xf numFmtId="0"/></cellXfs></styleSheet>"#;
const STRINGS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="0" uniqueCount="0"/>"#;
const REL_TYPE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn column_letters(mut index: usize) -> String {
    let mut letters = Vec::new();
    loop {
        letters.push(b'A' + u8::try_from(index % 26).expect("letter"));
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    letters.reverse();
    String::from_utf8(letters).expect("ascii")
}

/// One sheet as XML, every value stored as text so it reads back exactly as the CSV does.
fn sheet_xml(rows: &[Vec<String>]) -> String {
    let mut data = String::new();
    for (r, row) in rows.iter().enumerate() {
        write!(data, "<row r=\"{}\">", r + 1).expect("write");
        for (c, cell) in row.iter().enumerate().filter(|(_, v)| !v.is_empty()) {
            write!(
                data,
                "<c r=\"{}{}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                column_letters(c),
                r + 1,
                xml_escape(cell)
            )
            .expect("write");
        }
        data.push_str("</row>");
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{data}</sheetData></worksheet>"#
    )
}

pub(crate) fn workbook(sheets: &[(&str, Vec<Vec<String>>)], extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut listed = String::new();
    let mut rels = String::new();
    for (i, (name, _)) in sheets.iter().enumerate() {
        let n = i + 1;
        write!(
            listed,
            r#"<sheet name="{name}" sheetId="{n}" r:id="rId{n}"/>"#
        )
        .expect("write");
        write!(
            rels,
            r#"<Relationship Id="rId{n}" Type="{REL_TYPE}/worksheet" Target="worksheets/sheet{n}.xml"/>"#
        )
        .expect("write");
    }
    let extra_id = sheets.len() + 1;
    write!(
        rels,
        r#"<Relationship Id="rId{extra_id}" Type="{REL_TYPE}/styles" Target="styles.xml"/><Relationship Id="rId{}" Type="{REL_TYPE}/sharedStrings" Target="sharedStrings.xml"/>"#,
        extra_id + 1
    )
    .expect("write");
    let workbook_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{REL_TYPE}"><sheets>{listed}</sheets></workbook>"#
    );
    let workbook_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
    );
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut parts: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".into(), CONTENT_TYPES.into()),
        ("_rels/.rels".into(), ROOT_RELS.into()),
        ("xl/workbook.xml".into(), workbook_xml.into()),
        ("xl/_rels/workbook.xml.rels".into(), workbook_rels.into()),
        ("xl/styles.xml".into(), STYLES.into()),
        ("xl/sharedStrings.xml".into(), STRINGS.into()),
    ];
    for (i, (_, rows)) in sheets.iter().enumerate() {
        parts.push((
            format!("xl/worksheets/sheet{}.xml", i + 1),
            sheet_xml(rows).into_bytes(),
        ));
    }
    parts.extend(extra.iter().map(|(n, b)| ((*n).to_owned(), b.to_vec())));
    for (name, bytes) in parts {
        zip.start_file(name, SimpleFileOptions::default())
            .expect("start");
        zip.write_all(&bytes).expect("write");
    }
    zip.finish().expect("finish").into_inner()
}

/// The rows of a CSV text, header first, the way the reader sees them.
pub(crate) fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let table = read_csv(text.as_bytes(), b',', &CsvLimits::default())
        .expect("csv")
        .0;
    let mut rows = vec![table.column_names().to_vec()];
    rows.extend(table.window(0, table.row_count()).rows);
    rows
}

struct Setup {
    _data: tempfile::TempDir,
    folder: tempfile::TempDir,
    shell: Shell,
    project: ProjectId,
}

fn setup() -> Setup {
    let (data, folder, shell, view) = shell_with_project();
    Setup {
        _data: data,
        folder,
        shell,
        project: view.id,
    }
}

impl Setup {
    fn file(&self, name: &str) -> FileId {
        files_list(&self.shell, &self.project)
            .expect("files")
            .into_iter()
            .find(|f| f.name == name)
            .expect(name)
            .id
    }

    fn open(&self, name: &str) -> CleanSession {
        clean_open(&self.shell, &self.project, &self.file(name)).expect("open")
    }

    fn all_rows(&self, id: &str, count: usize) -> Vec<Vec<String>> {
        clean_window(&self.shell, id, 0, count)
            .expect("window")
            .rows
    }
}

fn survey_steps(shell: &Shell, id: &str) {
    for step in [
        Step::TrimSpaces { columns: None },
        Step::MakeDates {
            column: "date".into(),
            day_first: true,
        },
        Step::TextToNumbers {
            column: "price".into(),
        },
    ] {
        clean_add_step(shell, id, step).expect("step");
    }
    let groups = clean_suggest_groups(shell, id, "market").expect("groups");
    clean_add_step(
        shell,
        id,
        Step::MergeSpellings {
            column: "market".into(),
            groups,
        },
    )
    .expect("spellings");
    clean_add_step(shell, id, Step::RemoveDuplicateRows).expect("duplicates");
}

#[test]
fn the_survey_acceptance_run_gives_the_same_result_from_an_excel_copy() {
    let s = setup();
    let week3 = fs::read_to_string(format!("{FIXTURES}kisenyi_survey.csv")).expect("week 3");
    let week4 = fs::read_to_string(format!("{FIXTURES}kisenyi_survey_week4.csv")).expect("week 4");
    fs::write(s.folder.path().join("week3.csv"), &week3).expect("csv");
    fs::write(s.folder.path().join("week4.csv"), &week4).expect("csv");
    let book3 = workbook(&[("Survey", csv_rows(&week3))], &[]);
    fs::write(s.folder.path().join("week3.xlsx"), &book3).expect("xlsx");
    fs::write(
        s.folder.path().join("week4.xlsx"),
        workbook(&[("Survey", csv_rows(&week4))], &[]),
    )
    .expect("xlsx");

    let csv = s.open("week3.csv");
    let xlsx = s.open("week3.xlsx");
    assert_eq!(xlsx.format, Format::Xlsx);
    assert_eq!(xlsx.columns, csv.columns);
    assert_eq!(xlsx.row_count, 412);
    assert_eq!(
        s.all_rows(&xlsx.session_id, 500),
        s.all_rows(&csv.session_id, 500)
    );
    survey_steps(&s.shell, &csv.session_id);
    survey_steps(&s.shell, &xlsx.session_id);
    let (a, b) = (
        clean_state(&s.shell, &csv.session_id).expect("csv state"),
        clean_state(&s.shell, &xlsx.session_id).expect("xlsx state"),
    );
    assert_eq!((b.summary.rows_in, b.summary.rows_out), (412, 400));
    assert_eq!(a.summary, b.summary);
    assert_eq!(json_of(&a.needs_person), json_of(&b.needs_person));
    assert_eq!(
        s.all_rows(&xlsx.session_id, 500),
        s.all_rows(&csv.session_id, 500)
    );

    let from_csv = clean_save(&s.shell, &csv.session_id).expect("save csv");
    let from_xlsx = clean_save(&s.shell, &xlsx.session_id).expect("save xlsx");
    assert!(from_csv.note.is_none());
    // A workbook is saved as a new workbook, and a CSV file as a new CSV file.
    assert_eq!(from_csv.file.name, "week3 (cleaned).csv");
    assert_eq!(from_xlsx.file.name, "week3 (cleaned).xlsx");
    assert!(from_xlsx.note.as_deref().unwrap_or("").contains("Excel"));
    let read = |name: &str| fs::read_to_string(s.folder.path().join(name)).expect(name);
    let as_csv = clean_save_as(&s.shell, &xlsx.session_id, Some(SaveFormat::Csv)).expect("as csv");
    assert_eq!(as_csv.file.name, "week3 (cleaned 2).csv");
    assert!(as_csv.note.as_deref().unwrap_or("").contains("CSV"));
    assert_eq!(read(&as_csv.file.name), read(&from_csv.file.name));
    // The new workbook opens again and holds the same cleaned rows as the CSV copy.
    let saved = clean_open(&s.shell, &s.project, &from_xlsx.file.id).expect("open the copy");
    assert_eq!(saved.format, Format::Xlsx);
    assert_eq!(saved.row_count, 400);
    assert_eq!(
        s.all_rows(&saved.session_id, 500),
        s.all_rows(&xlsx.session_id, 500)
    );
    clean_close(&s.shell, &saved.session_id).expect("close");
    assert_eq!(
        fs::read(s.folder.path().join("week3.xlsx")).expect("original"),
        book3,
        "the workbook is never written to"
    );
    let again = clean_save(&s.shell, &xlsx.session_id).expect("again");
    assert_eq!(again.file.name, "week3 (cleaned 2).xlsx");

    clean_close(&s.shell, &csv.session_id).expect("close");
    clean_close(&s.shell, &xlsx.session_id).expect("close");

    // The steps saved for week 3 run on the week 4 workbook the same as on the week 4 CSV.
    let (csv4, xlsx4) = (s.open("week4.csv"), s.open("week4.xlsx"));
    let from = s.file("week3.xlsx");
    let ran_csv = clean_reuse(&s.shell, &csv4.session_id, &from).expect("reuse csv");
    let ran_xlsx = clean_reuse(&s.shell, &xlsx4.session_id, &from).expect("reuse xlsx");
    assert_eq!(
        ran_xlsx.state.as_ref().map(|x| x.summary),
        ran_csv.state.as_ref().map(|x| x.summary)
    );
    assert_eq!(
        s.all_rows(&xlsx4.session_id, 400),
        s.all_rows(&csv4.session_id, 400)
    );
}

fn json_of(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("json")
}

#[test]
fn a_workbook_lists_its_sheets_opens_one_and_says_what_it_will_not_keep() {
    let s = setup();
    let extra: &[(&str, &[u8])] = &[("xl/vbaProject.bin", b"\x00"), ("xl/media/a.png", b"x")];
    let sheets = [
        ("Prices", csv_rows("item,price\nbeans,5\n")),
        ("Visits", csv_rows("village,count\nA,2\nB,3\n")),
    ];
    fs::write(s.folder.path().join("book.xlsx"), workbook(&sheets, extra)).expect("xlsx");
    let first = s.open("book.xlsx");
    assert_eq!(first.sheets, ["Prices", "Visits"]);
    assert_eq!(first.sheet.as_deref(), Some("Prices"));
    assert_eq!(first.columns, ["item", "price"]);
    let kept = first.not_kept.join(" ");
    assert!(
        kept.contains("Macros") && kept.contains("Pictures"),
        "{kept}"
    );
    assert!(!kept.contains("Charts"));
    assert!(first.state.blocked.is_none() && first.notices.is_empty());

    let file = s.file("book.xlsx");
    let second = clean_open_sheet(&s.shell, &s.project, &file, Some("Visits")).expect("sheet");
    assert_eq!(
        (second.row_count, second.sheet.as_deref()),
        (2, Some("Visits"))
    );
    let missing = clean_open_sheet(&s.shell, &s.project, &file, Some("Nope")).expect_err("sheet");
    assert_eq!(missing.code, "no-such-sheet");
    for text in [json_of(&first), json_of(&second)] {
        assert!(
            !text.contains(&*s.folder.path().to_string_lossy()),
            "{text}"
        );
    }
}

#[test]
fn files_that_are_not_workbooks_fail_in_plain_words() {
    let s = setup();
    fs::write(s.folder.path().join("fake.xlsx"), "name,amount\nA,1\n").expect("fake");
    let error = clean_open(&s.shell, &s.project, &s.file("fake.xlsx")).expect_err("not xlsx");
    assert!(!error.message.contains(&*s.folder.path().to_string_lossy()));
    assert!(
        matches!(error.code.as_str(), "not-xlsx" | "damaged"),
        "{error}"
    );
    let empty = workbook(&[("Blank", Vec::new())], &[]);
    fs::write(s.folder.path().join("blank.xlsx"), empty).expect("blank");
    let error = clean_open(&s.shell, &s.project, &s.file("blank.xlsx")).expect_err("empty");
    assert_eq!(error.code, "empty-sheet");
}

#[test]
fn csv_notices_say_what_was_changed_while_reading() {
    let s = setup();
    // 0xE9 alone is not UTF-8, so the line is read as Windows-1252.
    let bytes = b"name,name,\nCaf\xE9,x,y\n\nB,z,w\n\n";
    fs::write(s.folder.path().join("odd.csv"), bytes).expect("odd");
    let session = s.open("odd.csv");
    let text = session.notices.join(" ");
    assert_eq!(session.row_count, 2);
    assert!(
        text.contains("column names were empty or repeated"),
        "{text}"
    );
    assert!(text.contains("blank line"), "{text}");
    assert!(text.contains("Windows-1252"), "{text}");
    assert!(!text.contains("--") && !text.contains('\u{2014}'));
    fs::write(s.folder.path().join("fine.csv"), "a\n1\n").expect("fine");
    assert!(s.open("fine.csv").notices.is_empty());
}

#[test]
fn a_typed_fix_is_a_step_that_stays_with_its_row() {
    let s = setup();
    fs::write(
        s.folder.path().join("t.csv"),
        "name,amount\nA,1\nA,1\nB,x\nC,x\n",
    )
    .expect("csv");
    let id = s.open("t.csv").session_id;
    clean_add_step(&s.shell, &id, Step::RemoveDuplicateRows).expect("dups");
    let state = clean_fix_cell(&s.shell, &id, 1, 1, "7").expect("fix");
    assert_eq!(state.steps.len(), 2);
    assert!(matches!(
        &state.steps[1].step,
        Step::SetCell { source_row: 2, column, value } if column == "amount" && value == "7"
    ));
    // Typing again into the same cell replaces the fix and does not add a step.
    let again = clean_fix_cell(&s.shell, &id, 1, 1, "8").expect("again");
    assert_eq!(again.steps.len(), 2);
    assert_eq!(s.all_rows(&id, 10)[1], ["B", "8"]);

    // Taking the duplicate step out moves every row, and the fix stays with row B.
    let removed = clean_remove_step(&s.shell, &id, 0).expect("remove");
    assert_eq!(removed.steps.len(), 1);
    assert_eq!(s.all_rows(&id, 10)[2], ["B", "8"]);
    clean_close(&s.shell, &id).expect("close");

    // The fix was saved with the steps, so it is there when the file is opened again.
    let reopened = s.open("t.csv");
    assert_eq!(reopened.state.steps.len(), 1);
    assert_eq!(s.all_rows(&reopened.session_id, 10)[2], ["B", "8"]);
    let undone = clean_undo(&s.shell, &reopened.session_id).expect("undo");
    assert!(undone.steps.is_empty());
    assert_eq!(s.all_rows(&reopened.session_id, 10)[2], ["B", "x"]);
    assert_eq!(
        clean_fix_cell(&s.shell, &reopened.session_id, 9, 0, "z")
            .expect_err("no such row")
            .code,
        "not-found"
    );
}

#[test]
fn typed_fixes_do_not_travel_to_another_file_and_are_counted_apart_from_steps() {
    let s = setup();
    fs::write(s.folder.path().join("a.csv"), "k,v\n1,x\n2,y\n").expect("a");
    fs::write(s.folder.path().join("b.csv"), "k,v\n1,p\n2,q\n").expect("b");
    let a = s.open("a.csv").session_id;
    clean_fix_cell(&s.shell, &a, 1, 1, "FIXED").expect("fix");
    clean_add_step(&s.shell, &a, Step::TrimSpaces { columns: None }).expect("trim");
    let b = s.open("b.csv").session_id;
    let reused = clean_reuse(&s.shell, &b, &s.file("a.csv")).expect("reuse");
    assert_eq!(reused.state.expect("ran").steps.len(), 1);
    assert_eq!(s.all_rows(&b, 10)[1], ["2", "q"]);

    let many = (0..MAX_STEPS + 1).map(|_| Step::TrimSpaces { columns: None });
    let mut list = StepList::new();
    list.push(Step::RemoveEmptyRows);
    assert!(within_limits(&list).is_ok());
    for step in many {
        list.push(step);
    }
    assert_eq!(
        within_limits(&list).expect_err("long").code,
        "steps-too-large"
    );
}

#[test]
fn open_sessions_are_counted_by_size_and_give_the_memory_back() {
    let s = setup();
    let rows: String = (0..2000).map(|i| format!("row number {i},{i}\n")).collect();
    fs::write(s.folder.path().join("big.csv"), format!("name,n\n{rows}")).expect("big");
    let one = s.open("big.csv");
    assert_eq!(one.state.row_count, 2000);
    let table_bytes = s.shell.memory().used();
    assert!(table_bytes > 0);
    clean_close(&s.shell, &one.session_id).expect("close");
    assert_eq!(s.shell.memory().used(), 0);

    // Room for one table and half of another: the first open fits, the second does not.
    s.shell.memory().set_budget(table_bytes + table_bytes / 2);
    let first = s.open("big.csv");
    let refused = clean_open(&s.shell, &s.project, &s.file("big.csv")).expect_err("too big");
    assert_eq!(refused.code, "too-much-memory");
    assert_eq!(s.shell.open_sessions(), 1);
    assert_eq!(s.shell.memory().used(), table_bytes);

    // A cleaned copy needs room too. Refused, the steps stay as they were.
    let step = Step::TrimSpaces { columns: None };
    let refused = clean_add_step(&s.shell, &first.session_id, step).expect_err("no room for copy");
    assert_eq!(refused.code, "too-much-memory");
    let state = clean_state(&s.shell, &first.session_id).expect("state");
    assert!(state.steps.is_empty());
    assert_eq!(s.shell.memory().used(), table_bytes);

    // Closing gives it all back.
    clean_close(&s.shell, &first.session_id).expect("close");
    assert_eq!(s.shell.memory().used(), 0);
    s.open("big.csv");
}

#[test]
fn each_sheet_keeps_its_own_saved_steps() {
    let s = setup();
    let sheets = [
        ("Jan", csv_rows("k,v\n1,x\n2,y\n")),
        ("Feb", csv_rows("k,v\n1,p\n2,q\n")),
    ];
    fs::write(s.folder.path().join("sales.xlsx"), workbook(&sheets, &[])).expect("xlsx");
    let file = s.file("sales.xlsx");
    let jan = s.open("sales.xlsx").session_id;
    clean_fix_cell(&s.shell, &jan, 1, 1, "JAN FIX").expect("fix");

    let feb = clean_open_sheet(&s.shell, &s.project, &file, Some("Feb")).expect("feb");
    assert!(feb.state.steps.is_empty());
    assert_eq!(s.all_rows(&feb.session_id, 10)[1], ["2", "q"]);
    clean_add_step(
        &s.shell,
        &feb.session_id,
        Step::TrimSpaces { columns: None },
    )
    .expect("trim");

    let again = s.open("sales.xlsx");
    assert_eq!(again.state.steps.len(), 1);
    assert_eq!(s.all_rows(&again.session_id, 10)[1], ["2", "JAN FIX"]);
}

#[test]
fn a_file_with_steps_only_on_a_later_sheet_still_counts_and_can_be_reused() {
    let s = setup();
    let sheets = [
        ("Jan", csv_rows("k,v\n1,x\n")),
        ("Feb", csv_rows("k,v\n1,p\n")),
    ];
    fs::write(s.folder.path().join("sales.xlsx"), workbook(&sheets, &[])).expect("xlsx");
    fs::write(s.folder.path().join("next.csv"), "k,v\n1, z \n").expect("csv");
    let sales = s.file("sales.xlsx");
    let feb = clean_open_sheet(&s.shell, &s.project, &sales, Some("Feb")).expect("feb");
    clean_add_step(
        &s.shell,
        &feb.session_id,
        Step::TrimSpaces { columns: None },
    )
    .expect("trim");

    let rows = files_list(&s.shell, &s.project).expect("files");
    let row = rows.iter().find(|r| r.name == "sales.xlsx").expect("row");
    assert!(row.has_steps, "steps on a later sheet must show");

    let next = s.open("next.csv");
    let reused = clean_reuse(&s.shell, &next.session_id, &sales).expect("reuse");
    assert_eq!(reused.state.expect("applied").steps.len(), 1);
}
