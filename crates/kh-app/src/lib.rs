//! The window shell: forwards commands from the interface to the Rust crates.

#![forbid(unsafe_code)]

mod annotate_commands;
mod bench;
mod close;
mod commands;
mod dashboards_commands;
mod design_commands;
mod dialogs;
mod docs_commands;
mod first_job_commands;
mod one_copy;
mod sheets_commands;
mod slides_commands;
mod update_commands;

use std::sync::{Arc, Mutex};
use std::time::Instant;

use tauri::Manager;
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use kh_service::Shell;

use bench::{BenchState, append_bench_line, load_table, non_empty_env_path};

/// Keeps the one copy lock open until the app exits.
struct LockHeld {
    _file: std::fs::File,
}

fn bench_state(started_at: Instant) -> BenchState {
    let Some(bench_out) = non_empty_env_path("KH_BENCH_OUT") else {
        // Skip loading KH_CSV outside bench mode so idle launches hold no table in memory.
        return BenchState {
            started_at,
            table: None,
            load_error: None,
            cell_0_0_override: Mutex::new(None),
            bench_out: None,
            bench_lock: Mutex::new(()),
        };
    };

    let csv_result = match non_empty_env_path("KH_CSV") {
        Some(path) => load_table(&path),
        None => Err("No CSV file was set. Provide the KH_CSV environment variable.".to_owned()),
    };

    let table = match csv_result {
        Ok(t) => Some(t),
        Err(msg) => {
            let line = serde_json::json!({
                "event": "error",
                "message": msg,
            })
            .to_string();
            let _ = append_bench_line(&bench_out, &line);
            std::process::exit(1);
        }
    };

    BenchState {
        started_at,
        table,
        load_error: None,
        cell_0_0_override: Mutex::new(None),
        bench_out: Some(bench_out),
        bench_lock: Mutex::new(()),
    }
}

/// Opens the window and runs until it closes. `started_at` is when `main` began, for bench mode.
pub fn run(started_at: Instant) {
    let result = tauri::Builder::default()
        // Used from Rust only. The interface is granted none of its permissions.
        .plugin(tauri_plugin_dialog::init())
        .manage(bench_state(started_at))
        .manage(close::CloseState::default())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && !close::on_close_requested(window)
            {
                api.prevent_close();
            }
        })
        .setup(|app| {
            // Bench runs start many copies on purpose, so they skip the guard.
            let mut only_copy = false;
            if non_empty_env_path("KH_BENCH_OUT").is_none() {
                match one_copy::claim(&app.path().app_data_dir()?)? {
                    one_copy::Claim::Held(file) => {
                        app.manage(LockHeld { _file: file });
                        only_copy = true;
                    }
                    one_copy::Claim::Unprotected => {}
                    one_copy::Claim::Taken => {
                        app.dialog()
                            .message(one_copy::ALREADY_OPEN)
                            .kind(MessageDialogKind::Info)
                            .blocking_show();
                        std::process::exit(0);
                    }
                }
            }
            let shell = Shell::new(app.path().app_data_dir()?)?;
            app.manage(Arc::new(shell));
            let folder = app.path().app_data_dir()?.join("updates");
            let updates = update_commands::Updates::new(folder, only_copy);
            app.manage(Arc::new(updates));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bench::get_meta,
            bench::get_window,
            bench::set_cell_0_0,
            bench::bench_ready,
            bench::bench_scroll,
            bench::bench_edit,
            bench::bench_error,
            close::app_close_ready,
            commands::app_info,
            commands::app_print,
            commands::strings,
            commands::settings_get,
            commands::settings_save,
            commands::projects_recent,
            commands::project_pick,
            commands::project_open,
            commands::project_forget,
            first_job_commands::project_create,
            first_job_commands::project_open_example,
            first_job_commands::file_import,
            first_job_commands::project_open_in_file_manager,
            commands::files_list,
            commands::file_trash,
            commands::trash_list,
            commands::trash_restore,
            commands::trash_empty,
            commands::backup_create,
            commands::backup_restore,
            commands::backup_test,
            commands::clean_open,
            commands::clean_close,
            commands::clean_profile,
            commands::clean_window,
            commands::clean_preview,
            commands::clean_suggest_groups,
            commands::clean_state,
            commands::clean_add_step,
            commands::clean_undo,
            commands::clean_redo,
            commands::clean_move_step,
            commands::clean_set_enabled,
            commands::clean_remove_step,
            commands::clean_fix_cell,
            commands::clean_save,
            commands::clean_reuse,
            dashboards_commands::dash_files,
            dashboards_commands::dash_sheets,
            dashboards_commands::dash_open_source,
            dashboards_commands::dash_close,
            dashboards_commands::dash_state,
            dashboards_commands::dash_columns,
            dashboards_commands::dash_new,
            dashboards_commands::dash_load,
            dashboards_commands::dash_set,
            dashboards_commands::dash_save,
            dashboards_commands::dash_export_xlsx,
            dashboards_commands::dash_refresh,
            dashboards_commands::dash_open_saved,
            dashboards_commands::dash_reread,
            dashboards_commands::dash_save_picture,
            annotate_commands::annotate_open,
            annotate_commands::annotate_close,
            annotate_commands::annotate_sets,
            annotate_commands::annotate_file_columns,
            annotate_commands::annotate_create_set,
            annotate_commands::annotate_update_set,
            annotate_commands::annotate_delete_set,
            annotate_commands::annotate_queue,
            annotate_commands::annotate_label,
            annotate_commands::annotate_skip,
            annotate_commands::annotate_toggle_flag,
            annotate_commands::annotate_undo,
            annotate_commands::annotate_redo,
            annotate_commands::annotate_move_to,
            annotate_commands::annotate_move_by,
            annotate_commands::annotate_records,
            annotate_commands::annotate_pack_make,
            annotate_commands::annotate_pack_open,
            annotate_commands::annotate_labels_save,
            annotate_commands::annotate_labels_load,
            annotate_commands::annotate_reviews,
            annotate_commands::annotate_delete_review,
            annotate_commands::annotate_agreement,
            annotate_commands::annotate_disagreements,
            annotate_commands::annotate_decide,
            annotate_commands::annotate_clear_decision,
            annotate_commands::annotate_export,
            design_commands::design_list,
            design_commands::design_list_pictures,
            design_commands::design_list_drawings,
            design_commands::design_create,
            design_commands::design_open,
            design_commands::design_close,
            design_commands::design_state,
            design_commands::design_apply,
            design_commands::design_select_page,
            design_commands::design_undo,
            design_commands::design_redo,
            design_commands::design_add_picture,
            design_commands::design_add_svg,
            design_commands::design_trace_picture,
            design_commands::design_picture_data,
            design_commands::design_save,
            design_commands::design_save_picture,
            design_commands::design_save_svg,
            design_commands::design_pdf_begin,
            design_commands::design_pdf_page,
            design_commands::design_pdf_finish,
            design_commands::design_pdf_cancel,
            design_commands::design_table,
            slides_commands::slides_list,
            slides_commands::slides_list_pictures,
            slides_commands::slides_list_powerpoint,
            slides_commands::slides_import_pptx,
            slides_commands::slides_create,
            slides_commands::slides_open,
            slides_commands::slides_close,
            slides_commands::slides_state,
            slides_commands::slides_apply,
            slides_commands::slides_undo,
            slides_commands::slides_redo,
            slides_commands::slides_add_picture,
            slides_commands::slides_picture_data,
            slides_commands::slides_dashboard_charts,
            slides_commands::slides_add_chart,
            slides_commands::slides_save,
            slides_commands::slides_export,
            docs_commands::docs_list,
            docs_commands::docs_create,
            docs_commands::docs_open,
            docs_commands::docs_close,
            docs_commands::docs_set,
            docs_commands::docs_checkpoint,
            docs_commands::docs_undo,
            docs_commands::docs_redo,
            docs_commands::docs_discard_changes,
            docs_commands::docs_save,
            docs_commands::docs_find,
            docs_commands::docs_replace_all,
            docs_commands::docs_replace_one,
            docs_commands::docs_picture_files,
            docs_commands::docs_picture,
            docs_commands::docs_picture_data,
            docs_commands::docs_table_files,
            docs_commands::docs_table_info,
            docs_commands::docs_table_from_file,
            docs_commands::docs_import_word,
            docs_commands::docs_export_word,
            sheets_commands::sheets_files,
            sheets_commands::sheets_open,
            sheets_commands::sheets_close,
            sheets_commands::sheets_discard_changes,
            sheets_commands::sheets_state,
            sheets_commands::sheets_window,
            sheets_commands::sheets_set_cell,
            sheets_commands::sheets_copy,
            sheets_commands::sheets_paste,
            sheets_commands::sheets_paste_text,
            sheets_commands::sheets_clear,
            sheets_commands::sheets_fill,
            sheets_commands::sheets_replace,
            sheets_commands::sheets_sort,
            sheets_commands::sheets_sort_by,
            sheets_commands::sheets_filter_view,
            sheets_commands::sheets_insert,
            sheets_commands::sheets_delete,
            sheets_commands::sheets_add_sheet,
            sheets_commands::sheets_rename_sheet,
            sheets_commands::sheets_delete_sheet,
            sheets_commands::sheets_move_sheet,
            sheets_commands::sheets_set_format,
            sheets_commands::sheets_set_width,
            sheets_commands::sheets_set_frozen,
            sheets_commands::sheets_charts,
            sheets_commands::sheets_add_chart,
            sheets_commands::sheets_remove_chart,
            sheets_commands::sheets_undo,
            sheets_commands::sheets_redo,
            sheets_commands::sheets_save_xlsx,
            sheets_commands::sheets_save_csv,
            update_commands::update_check,
            update_commands::update_from_stick,
            update_commands::update_download,
            update_commands::update_install,
        ])
        .build(tauri::generate_context!());

    match result {
        Ok(app) => app.run(|handle, event| {
            if let tauri::RunEvent::Exit = event
                && let Some(updates) = handle.try_state::<Arc<update_commands::Updates>>()
            {
                updates.start_pending();
            }
        }),
        Err(err) => {
            eprintln!("Failed to run application: {err}");
            std::process::exit(1);
        }
    }
}
