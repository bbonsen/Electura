//! The library of a company or team: where it is, and getting its files for the page.
//!
//! The page does not name a place. The user picks one in a dialog of this app, and the page then asks
//! for what is there. A new place is tried first: it takes the place of the one in use when the page
//! has found parts in it and says so ([`team_keep`]). What the files mean is for the core; the last copy
//! of the library is kept by the page.

use crate::files::{file_name, walk};
use crate::keys::blocking;
use electura_fab::base64;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

/// Files of a library that hold text.
const TEXTS: [&str; 4] = ["csv", "kicad_sym", "kicad_mod", "kicad_dbl"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Source {
    Folder { path: PathBuf },
}

impl Source {
    fn shown(&self) -> Shown {
        match self {
            Source::Folder { path } => Shown { kind: "folder", place: path.to_string_lossy().into_owned() },
        }
    }
}

/// What the page is told of a source.
#[derive(Serialize, Debug, PartialEq)]
pub struct Shown {
    kind: &'static str,
    place: String,
}

/// A source that is being tried.
#[derive(Default)]
pub struct Team {
    next: Mutex<Option<Source>>,
}

impl Team {
    fn next(&self) -> std::sync::MutexGuard<'_, Option<Source>> {
        self.next.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn kept_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(|e| e.to_string())?.join("teamlib.json"))
}

fn kept(file: &Path) -> Option<Source> {
    std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok())
}

fn keep(file: &Path, source: &Source) -> Result<(), String> {
    let write = || {
        file.parent().map_or(Ok(()), std::fs::create_dir_all)?;
        std::fs::write(file, serde_json::to_string_pretty(source).unwrap_or_default())
    };
    write().map_err(|e| format!("Could not keep where the library is: {e}"))
}

/// The source that is being tried, or the one in use.
fn source(app: &AppHandle, new: bool) -> Result<Source, String> {
    let found = if new { app.state::<Team>().next().clone() } else { kept(&kept_file(app)?) };
    found.ok_or_else(|| "No library was chosen.".into())
}

/// The library in use, if there is one.
#[tauri::command]
pub async fn team_state(app: AppHandle) -> Result<Option<Shown>, String> {
    Ok(kept(&kept_file(&app)?).map(|s| s.shown()))
}

/// Let the user pick where a library is. `None` when nothing was picked.
#[tauri::command]
pub async fn team_choose(app: AppHandle, kind: String) -> Result<Option<Shown>, String> {
    let dialog = app.dialog().file();
    let picked = match kind.as_str() {
        "folder" => dialog.set_title("Folder of the library").blocking_pick_folder(),
        _ => return Err("This is no kind of library.".into()),
    };
    let Some(picked) = picked else { return Ok(None) };
    let source = Source::Folder { path: picked.into_path().map_err(|e| e.to_string())? };
    let shown = source.shown();
    *app.state::<Team>().next() = Some(source);
    Ok(Some(shown))
}

/// Use the source that was tried from now on.
#[tauri::command]
pub async fn team_keep(app: AppHandle) -> Result<(), String> {
    let source = source(&app, true)?;
    keep(&kept_file(&app)?, &source)?;
    *app.state::<Team>().next() = None;
    Ok(())
}

/// Use no library any more. What is at its place stays as it is.
#[tauri::command]
pub async fn team_forget(app: AppHandle) -> Result<(), String> {
    *app.state::<Team>().next() = None;
    match std::fs::remove_file(kept_file(&app)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Could not forget the library: {e}")),
        _ => Ok(()),
    }
}

// ---- its files ------------------------------------------------------------------------------------------------

/// The files of a library by their path from the folder's own name on.
#[derive(Serialize, Debug, Default, PartialEq)]
pub struct Files {
    /// The name of the folder.
    name: String,
    texts: BTreeMap<String, String>,
    /// As base64: text that is not UTF-8, for the page to make sense of.
    data: BTreeMap<String, String>,
}

impl Files {
    fn add(&mut self, name: String, path: &Path) -> Result<(), String> {
        match String::from_utf8(std::fs::read(path).map_err(|e| format!("Could not read {name}: {e}"))?) {
            Ok(text) => drop(self.texts.insert(name, text)),
            Err(e) => drop(self.data.insert(name, base64::encode(e.as_bytes()))),
        }
        Ok(())
    }
}

/// Is this a file of a library? Hidden folders, such as that of git, are left alone.
fn belongs(path: &str, folder: bool) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let ending = || name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    !name.starts_with('.') && (folder || name == "library.json" || TEXTS.contains(&ending().as_str()))
}

fn in_folder(dir: &Path) -> Result<Files, String> {
    if !dir.is_dir() {
        return Err(format!("The folder {} cannot be reached.", dir.display()));
    }
    let mut out = Files { name: file_name(dir), ..Files::default() };
    let (name, mut size) = (out.name.clone(), 0);
    walk(dir, &name, &belongs, 0, &mut size, &mut |name, path| out.add(name, path))?;
    Ok(out)
}

fn files(source: &Source) -> Result<Files, String> {
    match source {
        Source::Folder { path } => in_folder(path),
    }
}

/// The files of the library as they are now; with `new` of the one that is being tried.
#[tauri::command]
pub async fn team_files(app: AppHandle, new: bool) -> Result<Files, String> {
    let source = source(&app, new)?;
    blocking(move || files(&source)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn new(name: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("electura-team-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
        fn file(&self, name: &str, data: impl AsRef<[u8]>) {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, data).unwrap();
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn two_computers_see_what_changes_in_a_shared_folder() {
        let (shared, one, two) = (Temp::new("shared"), Temp::new("one"), Temp::new("two"));
        shared.file("parts.csv", "Number,Value\nEX-1,10k\n");
        let settings = [one.0.join("teamlib.json"), two.0.join("deep/teamlib.json")];
        for s in &settings {
            assert_eq!(kept(s), None);
            keep(s, &Source::Folder { path: shared.0.clone() }).unwrap();
        }
        let see = |s: &PathBuf| files(&kept(s).unwrap()).map(|f| f.texts.into_values().collect::<String>());
        assert_eq!(see(&settings[0]), see(&settings[1]));
        shared.file("parts.csv", "Number,Value\nEX-1,12k\n");
        for s in &settings {
            assert!(see(s).unwrap().contains("12k"));
        }
        std::fs::remove_dir_all(&shared.0).unwrap();
        assert!(see(&settings[0]).unwrap_err().contains("cannot be reached"));
    }

    #[test]
    fn only_files_of_a_library_are_read() {
        let (t, outside) = (Temp::new("files"), Temp::new("outside"));
        outside.file("secret.csv", "no");
        for name in ["library.json", "parts.csv", "other.json", "notes.txt", ".hidden.csv", ".git/config.csv", "symbols/Own.kicad_sym", "footprints/Own.pretty/F.kicad_mod"] {
            t.file(name, "x");
        }
        t.file("parts/old.CSV", b"Number,Value\n1,10 k\xd9\n");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.0.join("secret.csv"), t.0.join("link.csv")).unwrap();
            std::os::unix::fs::symlink(&outside.0, t.0.join("parts/linked")).unwrap();
        }
        let f = in_folder(&t.0).unwrap();
        let inside = |p: &String| p.strip_prefix(&format!("{}/", f.name)).unwrap().to_string();
        assert_eq!(f.texts.keys().map(inside).collect::<Vec<_>>(), ["footprints/Own.pretty/F.kicad_mod", "library.json", "parts.csv", "symbols/Own.kicad_sym"]);
        assert_eq!(f.data.iter().map(|(p, d)| (inside(p), base64::decode(d).unwrap())).collect::<Vec<_>>(), [("parts/old.CSV".to_string(), b"Number,Value\n1,10 k\xd9\n".to_vec())]);
    }
}
