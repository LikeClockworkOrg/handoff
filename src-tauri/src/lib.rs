mod commands;
mod logging;
mod shortcut;
mod state;
mod storage;
mod tray;
pub mod voice;

use state::AppState;
use tauri::{Manager, WindowEvent};

pub fn run() {
    logging::init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_macos_permissions::init())
        .plugin(shortcut::plugin())
        .setup(|app| {
            let default_dir = app.path().app_data_dir()?;
            let pointer = storage::read_pointer(&default_dir);
            let env = std::env::var_os(storage::DATA_DIR_ENV)
                .filter(|v| !v.is_empty())
                .map(std::path::PathBuf::from);
            let resolved = storage::resolve(env, &default_dir, &pointer, storage::find_volume);
            if resolved.relocated {
                tracing::info!(path = %resolved.dir.display(), "storage drive was renamed; following it");
                storage::write_pointer(
                    &default_dir,
                    &storage::Pointer {
                        data_dir: Some(resolved.dir.clone()),
                        ..pointer.clone()
                    },
                )?;
            }
            if let Some(missing) = &resolved.unavailable {
                tracing::warn!(path = %missing.display(), "storage location not reachable, recording disabled");
            }
            // Pointers written before drives were tracked by UUID learn it on the next start.
            if !resolved.env_override && resolved.unavailable.is_none() && pointer.data_dir.is_some() && pointer.volume.is_none() {
                if let Some(volume) = storage::volume_ref(&resolved.dir) {
                    storage::write_pointer(
                        &default_dir,
                        &storage::Pointer {
                            data_dir: Some(resolved.dir.clone()),
                            volume: Some(volume),
                            ..pointer.clone()
                        },
                    )?;
                }
            }
            let data_dir = resolved.dir.clone();
            let mut store = handoff_store::Store::open(&data_dir)?;
            tracing::info!(path = %data_dir.display(), "store opened");

            // A move copies the data and leaves the old folder until the new one has opened.
            if let Some(old) = pointer.cleanup.clone() {
                if !resolved.env_override && resolved.unavailable.is_none() && old != data_dir {
                    match storage::remove_data(&old) {
                        Ok(()) => tracing::info!(path = %old.display(), "removed data left at the old location"),
                        Err(e) => tracing::warn!(path = %old.display(), error = %e, "could not remove old data"),
                    }
                    storage::write_pointer(
                        &default_dir,
                        &storage::Pointer {
                            cleanup: None,
                            ..pointer.clone()
                        },
                    )?;
                }
            }

            if data_dir != default_dir {
                // The asset scope in tauri.conf.json covers $APPDATA only; let the Review screen
                // load thumbnails from the overridden folder too.
                app.asset_protocol_scope()
                    .allow_directory(data_dir.join("runs"), true)?;
            }

            // A run left in `recording` means the app died mid-session; close it so it shows
            // up for review instead of blocking new recordings.
            if let Some(run) = store.open_run()? {
                tracing::warn!(run = run.id, "closing run left open by a previous session");
                store.end_run(run.id, handoff_capture::now_ms())?;
            }

            let offline = store.setting("offline")?.as_deref() == Some("true");
            handoff_analyze::net::set_offline(offline);
            tracing::info!(offline, "network: Ollama on this computer only; downloads {}", if offline { "off" } else { "on request" });

            app.manage(AppState::new(store, default_dir, resolved));
            tray::build(app)?;
            // The input hook is not started here: only a recording, or the check in Settings,
            // reads the mouse and keyboard (handoff_capture::input).
            shortcut::register(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps a recording alive in the tray; Quit in the tray menu exits.
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                if state.session.lock().unwrap().is_some() {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::record::start_recording,
            commands::record::pause_recording,
            commands::record::resume_recording,
            commands::record::stop_recording,
            commands::record::recording_status,
            commands::library::list_tasks,
            commands::library::list_runs,
            commands::library::finalize_run,
            commands::library::delete_run,
            commands::review::run_detail,
            commands::review::purge_app,
            commands::review::clear_title,
            commands::review::delete_frame,
            commands::review::mark_pause,
            commands::review::remove_pause,
            commands::analyze::ollama_status,
            commands::analyze::pull_model,
            commands::analyze::ocr_status,
            commands::analyze::download_ocr_models,
            commands::analyze::analyze_run,
            commands::analyze::list_steps,
            commands::analyze::update_step,
            commands::analyze::set_step_keep,
            commands::notes::add_note_now,
            commands::settings::check_input,
            commands::review::set_mask_active,
            commands::procedure::get_procedure,
            commands::analyze::swap_steps,
            commands::analyze::merge_steps,
            commands::analyze::split_step,
            commands::analyze::set_step_frame,
            commands::analyze::set_step_markup,
            commands::procedure::build_procedure,
            commands::library::search,
            commands::library::shared_guides,
            commands::follow::open_guide,
            commands::follow::follow_guide,
            commands::follow::following,
            commands::follow::follow_page,
            commands::follow::follow_watch,
            commands::follow::follow_close,
            commands::follow::follow_record,
            commands::follow::follow_stop,
            commands::follow::guide_check,
            commands::video::make_overview,
            commands::video::overview_captions,
            commands::video::remake_overview,
            commands::video::overview_of,
            commands::video::play_overview,
            commands::brand::brands,
            commands::brand::save_brand,
            commands::brand::delete_brand,
            commands::brand::set_default_brand,
            commands::brand::check_brand_font,
            commands::brand::brand_logo_preview,
            commands::brand::brand_sample_pdf,
            commands::brand::export_brand_file,
            commands::brand::import_brand_file,
            commands::video::overview_estimate,
            commands::follow::save_guide_check,
            commands::procedure::correct_procedure,
            commands::procedure::procedure_changes,
            commands::procedure::undo_correction,
            commands::procedure::procedure_questions,
            commands::procedure::answer_question,
            commands::procedure::skip_question,
            commands::procedure::export_procedure,
            commands::pack::export_pack,
            commands::settings::test_screenshot,
            tray::note_closed,
            commands::notes::add_note,
            commands::notes::list_notes,
            commands::notes::update_note,
            commands::notes::delete_note,
            commands::voice::voice_status,
            commands::voice::start_voice,
            commands::voice::stop_voice,
            commands::voice::cancel_voice,
            commands::voice::download_whisper_model,
            commands::analyze::export_run,
            commands::settings::list_exclusions,
            commands::settings::add_exclusion,
            commands::settings::remove_exclusion,
            commands::settings::app_suggestions,
            commands::settings::get_settings,
            commands::settings::set_setting,
            commands::settings::permissions_status,
            commands::settings::request_permission,
            commands::settings::prime_screen_capture,
            commands::settings::system_accent,
            commands::settings::storage_usage,
            commands::storage::storage_location,
            commands::storage::move_storage,
            commands::storage::restart_app,
            commands::report::problem_report_info,
            commands::report::send_problem_report,
            commands::report::log_ui_error,
            commands::report::dismiss_crash_notice,
            commands::review::blur_frame_region,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Handoff");
}
