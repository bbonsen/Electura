//! Electura desktop app.
//!
//! The window shows the same web UI as the browser build (`ui/`), with the core running as
//! WebAssembly inside it. This shell adds only what a web page cannot do: native dialogs,
//! reading and writing project files, fetching component data from hosts that do not allow
//! cross-origin requests, and the assistant's requests with the user's keys. Each of these has a module of its own; its commands are listed below.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ask;
mod files;
mod keys;
mod net;

fn main() {
    let app = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let app = app.menu(ask::quit_menu).on_menu_event(|app, event| {
        if event.id() == "quit" {
            ask::leave(app);
        }
    });
    app
        .plugin(tauri_plugin_dialog::init())
        .manage(files::Granted::default())
        .manage(ask::Asking::default())
        .manage(keys::Services::default())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                ask::leave(tauri::Manager::app_handle(window));
            }
        })
        .invoke_handler(tauri::generate_handler![
            ask::confirm,
            ask::ready_to_leave,
            files::open_text_file,
            files::open_text_files,
            files::open_text_folder,
            files::save_text_file,
            files::write_text_file,
            files::save_text_files,
            files::save_data_file,
            net::http_get,
            keys::service_allow,
            keys::service_forget,
            keys::key_set,
            keys::key_present,
            keys::key_delete,
            keys::model_request,
            keys::model_stop,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Electura");
}
