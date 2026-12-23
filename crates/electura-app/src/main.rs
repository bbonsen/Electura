//! Electura desktop app.
//!
//! The window shows the same web UI as the browser build (`ui/`), with the core running as
//! WebAssembly inside it. This shell adds only what a web page cannot do: native file dialogs,
//! reading and writing project files, and fetching component data from hosts that do not allow
//! cross-origin requests.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::State;
use tauri_plugin_dialog::DialogExt;

/// Hosts the app may fetch component data from. Keep in step with `scripts/dev-server.mjs`.
const ALLOWED_HOSTS: &[&str] = &["easyeda.com", "jlcsearch.tscircuit.com"];

/// Largest response accepted from a component-data host.
const MAX_RESPONSE_BYTES: u64 = 32 * 1024 * 1024;

/// Files the user picked in a dialog during this session. The page may write only to these, so
/// a bug in the page can never turn "save" into writing arbitrary files.
#[derive(Default)]
struct Granted(Mutex<HashSet<PathBuf>>);

impl Granted {
    fn add(&self, path: &Path) {
        if let Ok(mut set) = self.0.lock() {
            set.insert(path.to_path_buf());
        }
    }
    fn has(&self, path: &Path) -> bool {
        self.0.lock().map(|set| set.contains(path)).unwrap_or(false)
    }
}

#[derive(Serialize)]
struct OpenedFile {
    name: String,
    path: Option<String>,
    text: String,
}

#[derive(Deserialize)]
struct OutFile {
    name: String,
    text: String,
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("Could not read {}: {e}", path.display()))
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

#[tauri::command]
async fn open_text_file(
    app: tauri::AppHandle,
    granted: State<'_, Granted>,
    description: String,
    extensions: Vec<String>,
) -> Result<Option<OpenedFile>, String> {
    let ext: Vec<&str> = extensions.iter().map(String::as_str).collect();
    let Some(picked) = app.dialog().file().add_filter(description, &ext).blocking_pick_file() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let text = read(&path)?;
    granted.add(&path);
    Ok(Some(OpenedFile { name: file_name(&path), path: Some(path.to_string_lossy().into_owned()), text }))
}

#[tauri::command]
async fn open_text_files(app: tauri::AppHandle, description: String, extensions: Vec<String>) -> Result<Vec<OpenedFile>, String> {
    let ext: Vec<&str> = extensions.iter().map(String::as_str).collect();
    let Some(picked) = app.dialog().file().add_filter(description, &ext).blocking_pick_files() else {
        return Ok(vec![]);
    };
    let mut out = Vec::new();
    for p in picked {
        let path = p.into_path().map_err(|e| e.to_string())?;
        out.push(OpenedFile { name: file_name(&path), path: None, text: read(&path)? });
    }
    Ok(out)
}

#[tauri::command]
async fn save_text_file(
    app: tauri::AppHandle,
    granted: State<'_, Granted>,
    name: String,
    description: String,
    extensions: Vec<String>,
    text: String,
) -> Result<Option<String>, String> {
    let ext: Vec<&str> = extensions.iter().map(String::as_str).collect();
    let mut dialog = app.dialog().file().set_file_name(name);
    if !ext.is_empty() {
        dialog = dialog.add_filter(description, &ext);
    }
    let Some(picked) = dialog.blocking_save_file() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    write(&path, &text)?;
    granted.add(&path);
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// Overwrite a file the user opened or saved earlier in this session.
#[tauri::command]
async fn write_text_file(granted: State<'_, Granted>, path: String, text: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !granted.has(&path) {
        return Err("This file was not opened or saved in this session; use Save as.".to_string());
    }
    write(&path, &text)
}

/// Write several files into a folder the user picks. Returns how many were written.
#[tauri::command]
async fn save_text_files(app: tauri::AppHandle, files: Vec<OutFile>) -> Result<usize, String> {
    let Some(picked) = app.dialog().file().blocking_pick_folder() else {
        return Ok(0);
    };
    let dir = picked.into_path().map_err(|e| e.to_string())?;
    for f in &files {
        // Names come from the project file; never let one escape the chosen folder.
        let safe = Path::new(&f.name).file_name().ok_or_else(|| format!("Bad file name: {}", f.name))?;
        write(&dir.join(safe), &f.text)?;
    }
    Ok(files.len())
}

/// GET a URL on one of the allowed component-data hosts and return the body as text.
#[tauri::command]
async fn http_get(url: String) -> Result<String, String> {
    let parsed = url::Url::parse(&url).map_err(|e| format!("Bad URL: {e}"))?;
    let host = parsed.host_str().unwrap_or("");
    if parsed.scheme() != "https" || !ALLOWED_HOSTS.contains(&host) {
        return Err(format!("Requests to '{host}' are not allowed."));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let agent = ureq::AgentBuilder::new().redirects(0).timeout(std::time::Duration::from_secs(20)).build();
        let res = agent
            .get(parsed.as_str())
            .set("accept", "application/json")
            .set("user-agent", "Electura")
            .call()
            .map_err(|e| format!("Request failed: {e}"))?;
        let mut body = String::new();
        use std::io::Read;
        res.into_reader()
            .take(MAX_RESPONSE_BYTES)
            .read_to_string(&mut body)
            .map_err(|e| format!("Could not read the response: {e}"))?;
        Ok(body)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Granted::default())
        .invoke_handler(tauri::generate_handler![
            open_text_file,
            open_text_files,
            save_text_file,
            write_text_file,
            save_text_files,
            http_get
        ])
        .run(tauri::generate_context!())
        .expect("error while running Electura");
}
