//! Electura desktop app.
//!
//! The window shows the same web UI as the browser build (`ui/`), with the core running as
//! WebAssembly inside it. This shell adds only what a web page cannot do: native dialogs,
//! reading and writing project files, KiCad's libraries on this computer, fetching component data from hosts that do not allow
//! cross-origin requests, the requests of the assistant and to part suppliers with the user's keys, and the
//! plugins that are installed with what each may do. Each of these has a module of its own; its commands are listed below.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod archive;
mod ask;
mod files;
mod git;
mod keys;
mod libraries;
mod menus;
mod net;
mod plugins;
mod suppliers;
mod teamlib;

fn main() {
    let app = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let app = app.menu(menus::mac::first).on_menu_event(menus::mac::picked);
    app
        .plugin(tauri_plugin_dialog::init())
        .manage(files::Granted::default())
        .manage(ask::Asking::default())
        .manage(keys::Services::default())
        .manage(git::Working::default())
        .manage(suppliers::Suppliers::default())
        .manage(libraries::Libraries::default())
        .manage(teamlib::Team::default())
        .manage(plugins::Plugins::default())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                ask::leave(tauri::Manager::app_handle(window));
            }
        })
        .invoke_handler(tauri::generate_handler![
            ask::confirm,
            ask::ready_to_leave,
            menus::set_menus,
            files::open_text_file,
            files::open_text_files,
            files::open_data_files,
            files::open_text_folder,
            files::save_text_file,
            files::write_text_file,
            files::save_text_files,
            files::save_data_file,
            files::save_data_files,
            net::http_get,
            keys::service_allow,
            keys::service_forget,
            keys::key_set,
            keys::key_present,
            keys::key_delete,
            keys::model_request,
            keys::model_stop,
            suppliers::supplier_key_set,
            suppliers::supplier_key_present,
            suppliers::supplier_key_delete,
            suppliers::supplier_request,
            libraries::libraries_state,
            libraries::libraries_use,
            libraries::libraries_forget,
            libraries::libraries_index,
            libraries::libraries_symbol,
            libraries::libraries_footprint,
            libraries::libraries_model,
            libraries::libraries_download,
            libraries::libraries_stop,
            teamlib::team_state,
            teamlib::team_choose,
            teamlib::team_address,
            teamlib::team_files,
            teamlib::team_request,
            teamlib::team_token,
            teamlib::team_keep,
            teamlib::team_forget,
            plugins::plugins_list,
            plugins::plugin_code,
            plugins::plugin_install_file,
            plugins::plugin_install_example,
            plugins::plugin_install_address,
            plugins::plugin_enable,
            plugins::plugin_remove,
            plugins::plugin_fetch,
            plugins::plugin_save,
            plugins::plugin_open,
            git::repo_find,
            git::repo_link,
            git::repo_unlink,
            git::repo_copy,
            git::repo_open,
            git::repo_sign_in,
            git::repo_sign_out,
            git::repo_signed_in,
            git::repo_status,
            git::repo_history,
            git::repo_read,
            git::repo_disk,
            git::repo_author,
            git::repo_commit,
            git::repo_new_branch,
            git::repo_switch,
            git::repo_set_remote,
            git::repo_incoming,
            git::repo_forward,
            git::repo_merge,
            git::repo_fetch,
            git::repo_push,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Electura");
}
