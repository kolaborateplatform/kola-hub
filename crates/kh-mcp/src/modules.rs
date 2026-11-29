//! Tools for Sheets, Dashboards, Docs, Slides and Annotate. They only read, or write a new file beside the
//! original. Each one opens a read-only session, does its work and always closes the session again.
//! A read-only session never reads, writes, sets aside or removes a recovery file the app keeps, so a
//! tool call cannot change what the window finds the next time it opens.

use kh_service::{AppError, AppResult, Shell, annotate, dashboards, docs, sheets, slides};
use serde_json::{Value, json};

use crate::args::{Args, MAX_ROWS};

/// Columns one `sheets_read` call may return.
const MAX_COLUMNS: u32 = 26;

pub(crate) fn is_module_tool(name: &str) -> bool {
    name.starts_with("sheets_")
        || name.starts_with("dashboards_")
        || name.starts_with("docs_")
        || name.starts_with("slides_")
        || name.starts_with("annotate_")
}

fn to_json(value: &impl serde::Serialize) -> AppResult<Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal())
}

/// Runs `work` on an opened session and closes it whatever happens. A failed close is only
/// reported when the work itself went well.
fn bracket<S, R>(
    shell: &Shell,
    session_id: &str,
    opened: &S,
    work: impl FnOnce(&S) -> AppResult<R>,
    close: impl FnOnce(&Shell, &str) -> AppResult<()>,
) -> AppResult<R> {
    let outcome = work(opened);
    let closed = close(shell, session_id);
    let value = outcome?;
    closed?;
    Ok(value)
}

pub(crate) fn dispatch(shell: &Shell, name: &str, args: &Args) -> AppResult<Value> {
    match name {
        "sheets_list_files" => to_json(&sheets::sheets_files(shell, &args.project()?)?),
        "sheets_read" => sheets_read(shell, args),
        "sheets_export_copy" => sheets_export(shell, args),
        "dashboards_list" => to_json(&dashboards::dash_files(shell, &args.project()?)?),
        "dashboards_evaluate" => dashboards_evaluate(shell, args),
        "docs_list" => to_json(&docs::docs_list(shell, &args.project()?)?),
        "docs_read" => docs_read(shell, args),
        "docs_export_word" => docs_export(shell, args),
        "slides_list" => to_json(&slides::slides_list(shell, &args.project()?)?),
        "slides_read" => slides_read(shell, args),
        "slides_export_powerpoint" => slides_export(shell, args),
        "annotate_list_sets" => annotate_sets(shell, args),
        "annotate_read_records" => annotate_records(shell, args),
        _ => Err(AppError::internal()),
    }
}

fn open_sheet(shell: &Shell, args: &Args) -> AppResult<sheets::SheetsSession> {
    sheets::sheets_open_read_only(shell, &args.project()?, &args.file("fileId")?)
}

/// The place of the named sheet, or the first when none is named.
fn sheet_place(state: &sheets::SheetsState, wanted: Option<&str>) -> AppResult<usize> {
    let Some(wanted) = wanted else { return Ok(0) };
    state
        .sheets
        .iter()
        .position(|s| s.name == wanted)
        .ok_or_else(|| AppError::new("no-such-sheet", "The file has no sheet with that name."))
}

fn sheets_read(shell: &Shell, args: &Args) -> AppResult<Value> {
    let (start, count) = args.window()?;
    let column = args.start_column()?;
    let session = open_sheet(shell, args)?;
    bracket(
        shell,
        &session.session_id,
        &session,
        |s| {
            let place = sheet_place(&s.state, args.sheet()?.as_deref())?;
            let (row0, col0) = (to_u32(start), to_u32(column));
            let rows = to_u32(count.min(MAX_ROWS));
            let window =
                sheets::sheets_window(shell, &s.session_id, place, row0, col0, rows, MAX_COLUMNS)?;
            Ok(
                json!({ "sheets": to_json(&s.state.sheets)?, "notices": s.notices, "window": to_json(&window)? }),
            )
        },
        sheets::sheets_close,
    )
}

fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn sheets_export(shell: &Shell, args: &Args) -> AppResult<Value> {
    let format = args.format()?;
    let session = open_sheet(shell, args)?;
    bracket(
        shell,
        &session.session_id,
        &session,
        |s| {
            let saved = match format.as_str() {
                "xlsx" => sheets::sheets_save_xlsx(shell, &s.session_id)?,
                "csv" => {
                    let place = sheet_place(&s.state, args.sheet()?.as_deref())?;
                    sheets::sheets_save_csv(shell, &s.session_id, place)?
                }
                _ => {
                    return Err(AppError::new(
                        "bad-arguments",
                        "The argument \"format\" is missing or is not a valid value.",
                    ));
                }
            };
            to_json(&saved)
        },
        sheets::sheets_close,
    )
}

fn dashboards_evaluate(shell: &Shell, args: &Args) -> AppResult<Value> {
    let session = dashboards::dash_open_source_read_only(
        shell,
        &args.project()?,
        &args.file("fileId")?,
        args.sheet()?.as_deref(),
    )?;
    bracket(
        shell,
        &session.session_id,
        &session,
        |s| {
            let state =
                dashboards::dash_load(shell, &s.session_id, &args.file("dashboardFileId")?)?;
            let result = dashboards::dash_refresh(shell, &s.session_id)?;
            Ok(
                json!({ "dashboard": to_json(&state.dashboard)?, "problems": to_json(&state.problems)?, "result": to_json(&result)? }),
            )
        },
        dashboards::dash_close,
    )
}

fn docs_read(shell: &Shell, args: &Args) -> AppResult<Value> {
    let session = docs::docs_open_read_only(shell, &args.project()?, &args.file("fileId")?)?;
    bracket(
        shell,
        &session.session_id,
        &session,
        to_json,
        docs::docs_close,
    )
}

fn docs_export(shell: &Shell, args: &Args) -> AppResult<Value> {
    let session = docs::docs_open_read_only(shell, &args.project()?, &args.file("fileId")?)?;
    bracket(
        shell,
        &session.session_id,
        &session,
        |s| to_json(&docs::docs_export_word(shell, &s.session_id)?),
        docs::docs_close,
    )
}

fn slides_read(shell: &Shell, args: &Args) -> AppResult<Value> {
    let session = slides::slides_open_read_only(shell, &args.project()?, &args.file("fileId")?)?;
    bracket(
        shell,
        &session.session_id,
        &session,
        to_json,
        slides::slides_close,
    )
}

fn slides_export(shell: &Shell, args: &Args) -> AppResult<Value> {
    let session = slides::slides_open_read_only(shell, &args.project()?, &args.file("fileId")?)?;
    bracket(
        shell,
        &session.session_id,
        &session,
        |s| to_json(&slides::slides_export(shell, &s.session_id)?),
        slides::slides_close,
    )
}

fn annotate_sets(shell: &Shell, args: &Args) -> AppResult<Value> {
    to_json(&annotate::annotate_peek_sets(shell, &args.project()?)?)
}

fn annotate_records(shell: &Shell, args: &Args) -> AppResult<Value> {
    let (start, count) = args.window()?;
    let records = annotate::annotate_peek_records(
        shell,
        &args.project()?,
        args.set()?,
        to_u32(start),
        to_u32(count),
    )?;
    to_json(&records)
}
