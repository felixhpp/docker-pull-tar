pub mod commands;
pub mod config;
pub mod error;
pub mod models;
pub mod packager;
pub mod progress;
pub mod registry;
pub mod search;

use commands::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            commands::source_presets,
            commands::search_images,
            commands::get_tags,
            commands::list_image_tags,
            commands::list_tag_architectures,
            commands::get_default_output_dir,
            commands::list_local_files,
            commands::delete_local_file,
            commands::reveal_path,
            commands::start_download,
            commands::cancel_download,
            commands::load_packages_config,
            commands::save_packages_config,
            commands::export_packages_config,
            commands::import_packages_config,
            commands::validate_import_packages_config,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
