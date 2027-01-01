//! Native file dialogs, and reading and writing the files the user picked in them.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::State;
use tauri_plugin_dialog::DialogExt;

/// Files the user picked in a dialog during this session. The page may write only to these, so
/// a bug in the page can never turn "save" into writing arbitrary files. With each, a fingerprint of
/// what Electura last read from it or wrote to it, to see when another program has changed it.
#[derive(Default)]
pub struct Granted(Mutex<HashMap<PathBuf, u64>>);

pub fn fingerprint(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

impl Granted {
    pub fn add(&self, path: &Path, text: &str) {
        if let Ok(mut map) = self.0.lock() {
            map.insert(path.to_path_buf(), fingerprint(text));
        }
    }
    fn has(&self, path: &Path) -> bool {
        self.0.lock().is_ok_and(|map| map.contains_key(path))
    }
    /// Is this what Electura itself last read from the file or wrote to it?
    pub fn knows(&self, path: &Path, text: &str) -> bool {
        self.0.lock().is_ok_and(|map| map.get(path) == Some(&fingerprint(text)))
    }
}

#[derive(Serialize)]
pub struct OpenedFile {
    name: String,
    path: Option<String>,
    text: String,
}

#[derive(Deserialize)]
pub struct OutFile {
    name: String,
    text: String,
}

/// A file that is not text.
#[derive(Serialize, Deserialize)]
pub struct DataFile {
    name: String,
    data: Vec<u8>,
}

pub fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("Could not read {}: {e}", path.display()))
}

/// A file to import. Old formats are not text: the importer says what such a file is, better than
/// that it cannot be read.
fn read_import(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    Ok(String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

fn write(path: &Path, data: impl AsRef<[u8]>) -> Result<(), String> {
    std::fs::write(path, data).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

#[tauri::command]
pub async fn open_text_file(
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
    granted.add(&path, &text);
    Ok(Some(OpenedFile { name: file_name(&path), path: Some(path.to_string_lossy().into_owned()), text }))
}

#[tauri::command]
pub async fn open_text_files(app: tauri::AppHandle, description: String, extensions: Vec<String>) -> Result<Vec<OpenedFile>, String> {
    let ext: Vec<&str> = extensions.iter().map(String::as_str).collect();
    let Some(picked) = app.dialog().file().add_filter(description, &ext).blocking_pick_files() else {
        return Ok(vec![]);
    };
    let mut out = Vec::new();
    for p in picked {
        let path = p.into_path().map_err(|e| e.to_string())?;
        out.push(OpenedFile { name: file_name(&path), path: None, text: read_import(&path)? });
    }
    Ok(out)
}

/// Files of other programs that are not text.
#[tauri::command]
pub async fn open_data_files(app: tauri::AppHandle, description: String, extensions: Vec<String>) -> Result<Vec<DataFile>, String> {
    let ext: Vec<&str> = extensions.iter().map(String::as_str).collect();
    let Some(picked) = app.dialog().file().add_filter(description, &ext).blocking_pick_files() else {
        return Ok(vec![]);
    };
    let mut out = Vec::new();
    for p in picked {
        let path = p.into_path().map_err(|e| e.to_string())?;
        let data = std::fs::read(&path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
        out.push(DataFile { name: file_name(&path), data });
    }
    Ok(out)
}

/// What a folder may hold for the page to read it at once.
const FOLDER_LIMIT: u64 = 64_000_000;

/// The text files with one of these extensions in a folder the user picks and in those below it,
/// by their path from the folder's own name on. `None` when no folder was picked.
#[tauri::command]
pub async fn open_text_folder(app: tauri::AppHandle, description: String, extensions: Vec<String>) -> Result<Option<Vec<OpenedFile>>, String> {
    let Some(picked) = app.dialog().file().set_title(description).blocking_pick_folder() else {
        return Ok(None);
    };
    let dir = picked.into_path().map_err(|e| e.to_string())?;
    let (mut out, mut size) = (Vec::new(), 0);
    read_folder(&dir, &file_name(&dir), &extensions, 0, &mut size, &mut out)?;
    Ok(Some(out))
}

fn read_folder(dir: &Path, name: &str, extensions: &[String], depth: usize, size: &mut u64, out: &mut Vec<OpenedFile>) -> Result<(), String> {
    let keep = |inside: &str, folder: bool| folder || inside.rsplit_once('.').is_some_and(|(_, e)| extensions.iter().any(|x| e == x));
    walk(dir, name, &keep, depth, size, &mut |name, path| {
        out.push(OpenedFile { name, path: None, text: read(path)? });
        Ok(())
    })
}

/// Call `found` with the files in a folder and in those below it, by their path from `name` on. `keep`
/// says for a path, and whether it is a folder, if it is looked at.
pub fn walk(dir: &Path, name: &str, keep: &dyn Fn(&str, bool) -> bool, depth: usize, size: &mut u64, found: &mut dyn FnMut(String, &Path) -> Result<(), String>) -> Result<(), String> {
    let list = std::fs::read_dir(dir).map_err(|e| format!("Could not read {}: {e}", dir.display()))?;
    for entry in list.flatten() {
        let (path, inside) = (entry.path(), format!("{name}/{}", entry.file_name().to_string_lossy()));
        // Links are not followed: they may lead anywhere, or round in a circle.
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() && depth < 6 && keep(&inside, true) {
            walk(&path, &inside, keep, depth + 1, size, found)?;
        } else if kind.is_file() && keep(&inside, false) {
            *size += entry.metadata().map_or(0, |m| m.len());
            if *size > FOLDER_LIMIT {
                return Err("This folder holds too much to read at once. Choose a single library or project.".to_string());
            }
            found(inside, &path)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn save_text_file(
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
    granted.add(&path, &text);
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// Save a file that is not text, such as an archive, where the user picks.
#[tauri::command]
pub async fn save_data_file(app: tauri::AppHandle, name: String, description: String, extensions: Vec<String>, data: Vec<u8>) -> Result<Option<String>, String> {
    let ext: Vec<&str> = extensions.iter().map(String::as_str).collect();
    let Some(picked) = app.dialog().file().set_file_name(name).add_filter(description, &ext).blocking_save_file() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    write(&path, &data)?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// Overwrite a file the user opened or saved earlier in this session.
#[tauri::command]
pub async fn write_text_file(granted: State<'_, Granted>, path: String, text: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !granted.has(&path) {
        return Err("This file was not opened or saved in this session; use Save as.".to_string());
    }
    write(&path, &text)?;
    granted.add(&path, &text);
    Ok(())
}

/// Write several files into a folder the user picks. Returns how many were written.
#[tauri::command]
pub async fn save_text_files(app: tauri::AppHandle, files: Vec<OutFile>) -> Result<usize, String> {
    let Some(picked) = app.dialog().file().blocking_pick_folder() else {
        return Ok(0);
    };
    let dir = picked.into_path().map_err(|e| e.to_string())?;
    files.iter().try_for_each(|f| write_into(&dir, &f.name, f.text.as_bytes()))?;
    Ok(files.len())
}

/// The same for files that are not text.
#[tauri::command]
pub async fn save_data_files(app: tauri::AppHandle, files: Vec<DataFile>) -> Result<usize, String> {
    let Some(picked) = app.dialog().file().blocking_pick_folder() else {
        return Ok(0);
    };
    let dir = picked.into_path().map_err(|e| e.to_string())?;
    files.iter().try_for_each(|f| write_into(&dir, &f.name, &f.data))?;
    Ok(files.len())
}

/// Names come from the project file; never let one escape the chosen folder.
fn write_into(dir: &Path, name: &str, data: &[u8]) -> Result<(), String> {
    let safe = Path::new(name).file_name().ok_or_else(|| format!("Bad file name: {name}"))?;
    write(&dir.join(safe), data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_by_another_program_is_noticed() {
        let (granted, a) = (Granted::default(), Path::new("a.electura"));
        assert!(!granted.has(a) && !granted.knows(a, "x"));
        granted.add(a, "x");
        assert!(granted.has(a) && granted.knows(a, "x") && !granted.knows(a, "y"));
        granted.add(a, "y");
        assert!(granted.knows(a, "y") && !granted.knows(a, "x"));
    }

    #[test]
    fn files_stay_in_the_folder_they_are_written_to() {
        let dir = std::env::temp_dir().join(format!("electura-write-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("in")).unwrap();
        write_into(&dir.join("in"), "../a.SchDoc", &[0xd0, 0xcf, 0]).unwrap();
        let found = std::fs::read(dir.join("in/a.SchDoc"));
        let outside = dir.join("a.SchDoc").exists();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((found.unwrap(), outside), (vec![0xd0, 0xcf, 0], false));
        assert!(write_into(&dir, "..", b"").is_err());
    }

    #[test]
    fn a_folder_is_read_with_what_is_below_it() {
        let dir = std::env::temp_dir().join(format!("electura-folder-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Parts.pretty")).unwrap();
        for (name, text) in [("Parts.pretty/a.kicad_mod", "A"), ("b.kicad_mod", "B"), ("notes.txt", "x")] {
            std::fs::write(dir.join(name), text).unwrap();
        }
        // A link back to the folder must not lead round in a circle.
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dir, dir.join("round")).unwrap();
        let read = |limit_used: u64| {
            let (mut size, mut out) = (limit_used, Vec::new());
            read_folder(&dir, "top", &["kicad_mod".to_string()], 0, &mut size, &mut out).map(|_| {
                let mut found: Vec<(String, String)> = out.into_iter().map(|f| (f.name, f.text)).collect();
                found.sort();
                found
            })
        };
        let (whole, too_much) = (read(0), read(FOLDER_LIMIT));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(whole.unwrap(), [("top/Parts.pretty/a.kicad_mod".to_string(), "A".to_string()), ("top/b.kicad_mod".to_string(), "B".to_string())]);
        assert!(too_much.unwrap_err().contains("too much"));
    }
}
