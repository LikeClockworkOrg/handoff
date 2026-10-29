mod commands;
mod shortcut;
mod state;
mod tray;

use state::AppState;
use tauri::{Manager, WindowEvent};

pub fn run() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_macos_permissions::init())
        .plugin(shortcut::plugin())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let mut store = handoff_store::Store::open(&data_dir)?;
            tracing::info!(path = %data_dir.display(), "store opened");

            // A run left in `recording` means the app died mid-session; close it so it shows
            // up for review instead of blocking new recordings.
            if let Some(run) = store.open_run()? {
                tracing::warn!(run = run.id, "closing run left open by a previous session");
                store.end_run(run.id, handoff_capture::now_ms())?;
            }

            app.manage(AppState::new(store));
            tray::build(app)?;
            shortcut::register(app.handle());
            handoff_capture::input::ensure_started();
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
            commands::review::delete_frame,
            commands::review::mark_pause,
            commands::review::remove_pause,
            commands::analyze::ollama_status,
            commands::analyze::ocr_status,
            commands::analyze::download_ocr_models,
            commands::analyze::analyze_run,
            commands::analyze::list_steps,
            commands::analyze::update_step,
            commands::analyze::export_run,
            commands::settings::list_exclusions,
            commands::settings::add_exclusion,
            commands::settings::remove_exclusion,
            commands::settings::get_settings,
            commands::settings::set_setting,
            commands::settings::permissions_status,
            commands::settings::request_permission,
            commands::settings::storage_usage,
            commands::review::blur_frame_region,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Handoff");
}
