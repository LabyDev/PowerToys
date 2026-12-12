use crate::file_randomiser::{prune_history, PathPickCounts};
use crate::models::{AppStateData, FileSorterState, PersistedStats};
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::{Emitter, Manager};
mod file_randomiser;
mod file_sorter;
mod fileauditorcommands;
mod launch;
pub mod models;
mod quick_launch;
pub mod setting_commands;

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be registered first so a second launch is forwarded before other plugins start
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // Parse first: from-explorer reads the foreground window, which our own window would steal.
            let req = launch::parse_launch_args(&argv);
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
            if let Some(req) = req {
                let _ = app.emit("launch-request", req);
            }
        }))
        // Plugins
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        // App state
        .manage(models::settings::AppSettings::default())
        .manage(launch::LaunchState(Mutex::new(launch::parse_launch_args(
            &std::env::args().collect::<Vec<_>>(),
        ))))
        .manage(Mutex::new(AppStateData::default()))
        .manage(PathPickCounts(Mutex::new(HashMap::new())))
        .manage(file_sorter::UndoStack(Mutex::new(Vec::new())))
        .manage(Mutex::new(FileSorterState::default()))
        .manage(fileauditorcommands::TrackedProcessMap(Mutex::new(
            std::collections::HashMap::new(),
        )))
        .manage(fileauditorcommands::WatcherState(Mutex::new(None)))
        .setup(|app| {
            let handle = app.handle().clone();
            file_sorter::load_undo_stack(&handle);
            #[cfg(windows)]
            if let Ok(settings) = setting_commands::get_app_settings(handle.clone()) {
                let _ = quick_launch::sync_config(&settings.quick_launch.entries);
            }
            let stats_path = handle
                .path()
                .app_data_dir()
                .ok()
                .map(|d: std::path::PathBuf| d.join("randomiser_stats.json"));
            if let Some(path) = stats_path {
                if let Ok(content) = std::fs::read_to_string(path) {
                    if let Ok(stats) = serde_json::from_str::<PersistedStats>(&content) {
                        let retention_days = setting_commands::get_app_settings(handle.clone())
                            .ok()
                            .map(|s| s.file_randomiser.history_retention_days)
                            .unwrap_or(180);
                        let mut history = stats.history;
                        prune_history(&mut history, retention_days);
                        {
                            let app_data = handle.state::<Mutex<AppStateData>>();
                            let mut data = app_data.lock().unwrap();
                            data.history = history;
                            data.picks_since_decay = stats.picks_since_decay;
                        }
                        {
                            let counts = handle.state::<PathPickCounts>();
                            *counts.0.lock().unwrap() = stats.path_pick_counts;
                        }
                    }
                }
            }
            Ok(())
        })
        // Command handlers
        .invoke_handler(tauri::generate_handler![
            // Settings
            setting_commands::get_app_settings,
            setting_commands::set_app_settings,
            setting_commands::toggle_process_tracking,
            setting_commands::set_dark_mode,
            setting_commands::set_custom_background,
            setting_commands::clear_custom_background,
            setting_commands::set_randomness_level,
            setting_commands::restart_app,
            setting_commands::set_language,
            setting_commands::get_global_bookmarks,
            setting_commands::set_global_bookmarks,
            setting_commands::open_settings_folder,
            setting_commands::set_file_auditor_keybinds,
            setting_commands::toggle_auditor_process_tracking,
            setting_commands::get_file_sorter_settings,
            setting_commands::set_file_sorter_noise_patterns,
            setting_commands::set_file_sorter_case_sensitive,
            setting_commands::set_file_sorter_auto_group_similar,
            setting_commands::set_file_sorter_substring_match,
            setting_commands::quick_launch_apply,
            setting_commands::quick_launch_remove,
            setting_commands::quick_launch_hotkey_command,
            setting_commands::restart_explorer,
            // File randomiser
            launch::get_launch_request,
            file_randomiser::commands::randomiser_launch,
            file_randomiser::commands::get_app_state,
            file_randomiser::commands::add_path_via_dialog,
            file_randomiser::commands::remove_path,
            file_randomiser::commands::crawl_paths,
            file_randomiser::commands::pick_random_file,
            file_randomiser::commands::open_file_by_id,
            file_randomiser::commands::update_app_state,
            file_randomiser::commands::open_presets_folder,
            file_randomiser::commands::get_presets,
            file_randomiser::commands::save_preset,
            file_randomiser::commands::open_path,
            file_randomiser::commands::get_file_scores,
            file_randomiser::commands::set_preset_path_weights,
            file_randomiser::commands::update_file_bookmark,
            file_randomiser::commands::update_file_bookmarks_bulk,
            file_randomiser::commands::save_csv,
            file_randomiser::commands::export_bookmarks,
            // File sorter
            file_sorter::commands::get_sorter_state,
            file_sorter::commands::select_sort_directory,
            file_sorter::commands::set_sort_directory,
            file_sorter::commands::get_sort_preview,
            file_sorter::commands::replan_sort,
            file_sorter::commands::sort_files,
            file_sorter::commands::restore_last_sort,
            file_sorter::commands::set_similarity_threshold,
            file_sorter::commands::include_path,
            file_sorter::commands::exclude_path,
            file_sorter::commands::force_target,
            file_sorter::commands::set_forced_target,
            file_sorter::commands::rename_target_folder,
            file_sorter::commands::reveal_in_explorer,
            file_sorter::commands::add_manual_group,
            file_sorter::commands::add_manual_groups,
            file_sorter::commands::remove_manual_group,
            // File auditor
            fileauditorcommands::pick_audit_folder,
            fileauditorcommands::open_audit_folder,
            fileauditorcommands::audit_list_files,
            fileauditorcommands::open_audit_file,
            fileauditorcommands::forget_tracked_file,
            fileauditorcommands::close_tracked_file,
            fileauditorcommands::rename_tracked_file,
            fileauditorcommands::delete_to_trash,
            fileauditorcommands::watch_audit_folder,
            fileauditorcommands::stop_watching_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
