//! Electura desktop app.
//!
//! The window shows the same web UI as the browser build (`ui/`), with the core running as
//! WebAssembly inside it. This shell adds only what a web page cannot do: native dialogs,
//! reading and writing project files, and fetching component data from hosts that do not allow
//! cross-origin requests. Each of these has a module of its own; its commands are listed below.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ask;
mod files;
mod net;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(files::Granted::default())
        .invoke_handler(tauri::generate_handler![
            ask::confirm,
            files::open_text_file,
            files::open_text_files,
            files::save_text_file,
            files::write_text_file,
            files::save_text_files,
            net::http_get,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Electura");
}
