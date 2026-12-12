//! Tauri shell for AVIary: a thin layer that exposes `aviary-core` to the React UI.

/// Engine version, shown in Settings > About.
#[tauri::command]
fn app_version() -> &'static str {
    aviary_core::VERSION
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::default()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .invoke_handler(tauri::generate_handler![app_version])
        .run(tauri::generate_context!())
        .expect("error while running AVIary");
}
