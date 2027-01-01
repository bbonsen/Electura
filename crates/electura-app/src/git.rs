//! The repository a project is kept in: versions, branches, and exchanging them with GitHub or
//! another host. The work is in [`repo`]; here are the questions to the user, the list of repositories
//! they agreed to, and the sign-in.
//!
//! Git runs programs a repository asks for (hooks, filters), so nothing of git is started in a folder
//! before the user has agreed to it in a dialog of this app. The page cannot answer that dialog.

pub mod repo;

use crate::files::{fingerprint, Granted};
use crate::keys::{System, Vault};
use crate::ask;
pub use repo::{checked_address, Address, Failure};
use repo::{address, projects_in, real, root_of, same_project, Git, Incoming, Repo, SignIn, Status, Version};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

type Result<T> = std::result::Result<T, Failure>;

/// One thing at a time: git locks a repository, and a second click should wait instead of fail.
#[derive(Default)]
pub struct Working(Mutex<()>);

async fn blocking<T: Send + 'static>(app: AppHandle, work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let working = app.state::<Working>();
        let _one = working.0.lock().unwrap_or_else(|e| e.into_inner());
        work()
    })
    .await
    .map_err(|e| Failure::new("other", e.to_string()))?
}

// ---- the repositories the user agreed to -------------------------------------------------------------

fn list_file(app: &AppHandle) -> Result<PathBuf> {
    Ok(app.path().app_config_dir().map_err(|e| e.to_string())?.join("repositories.json"))
}

fn agreed(file: &Path) -> BTreeSet<PathBuf> {
    stored(file)
}

fn stored<T: serde::de::DeserializeOwned + Default>(file: &Path) -> T {
    std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn agree(file: &Path, root: &Path, yes: bool) -> Result<()> {
    let mut list = agreed(file);
    if yes { list.insert(root.to_path_buf()) } else { list.remove(root) };
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(file, serde_json::to_string_pretty(&list).unwrap_or_default()).map_err(|e| format!("Could not keep the list of repositories: {e}"))?;
    Ok(())
}

/// The repository of a project the page names. It has to be one the user agreed to.
fn open(app: &AppHandle, path: &str) -> Result<Repo> {
    let path = Path::new(path);
    let root = root_of(path).ok_or_else(|| Failure::new("no-repository", "This project is not in a repository."))?;
    if !agreed(&list_file(app)?).contains(&root) || path.extension().is_none_or(|e| e != "electura" && e != "json") {
        return Err(Failure::new("not-linked", "This project is not linked to its repository."));
    }
    Repo::open(Git::find()?, &root, path, None)
}

// ---- the sign-in ----------------------------------------------------------------------------------------

/// The name in the key store. The keys for the assistant are under the bare address.
fn key_name(origin: &str) -> String {
    format!("git {origin}")
}

fn sign_in(origin: Option<&str>) -> Result<Option<SignIn>> {
    let Some(origin) = origin else { return Ok(None) };
    Ok(System.get(&key_name(origin))?.map(|secret| SignIn { origin: origin.into(), secret }))
}

/// The same repository, able to speak to the other one.
fn with_sign_in(app: &AppHandle, path: &str) -> Result<Repo> {
    let r = open(app, path)?;
    let origin = r.remote()?.and_then(|a| a.origin);
    Ok(r.with(sign_in(origin.as_deref())?))
}

/// Keep a token for the host of a repository.
#[tauri::command]
pub async fn repo_sign_in(app: AppHandle, url: String, token: String) -> Result<()> {
    let origin = checked_address(&url)?.origin.ok_or_else(|| Failure::new("address", "This repository is reached with a key of your own (ssh), not with a token."))?;
    let token = token.trim().to_string();
    if token.is_empty() || !token.chars().all(|c| c.is_ascii_graphic()) {
        return Err(Failure::new("sign-in", "This is not a token: it is empty or has spaces or special characters in it."));
    }
    blocking(app, move || Ok(System.set(&key_name(&origin), &token)?)).await
}

#[tauri::command]
pub async fn repo_sign_out(app: AppHandle, url: String) -> Result<()> {
    let Some(origin) = address(&url).origin else { return Ok(()) };
    blocking(app, move || Ok(System.delete(&key_name(&origin))?)).await
}

/// Is there a token for the host of a repository?
#[tauri::command]
pub async fn repo_signed_in(app: AppHandle, url: String) -> Result<bool> {
    let origin = address(&url).origin;
    blocking(app, move || Ok(sign_in(origin.as_deref())?.is_some())).await
}

// ---- linking -----------------------------------------------------------------------------------------------

/// What is known before anything is linked.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    git: bool,
    /// The folder of the repository the project is in.
    root: Option<String>,
    linked: bool,
    /// The folder the project is in, where a repository could begin.
    folder: Option<String>,
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[tauri::command]
pub async fn repo_find(app: AppHandle, path: String) -> Result<Found> {
    let list = agreed(&list_file(&app)?);
    blocking(app, move || {
        let path = Path::new(&path);
        let root = root_of(path);
        Ok(Found {
            git: Git::find().is_ok(),
            linked: root.as_ref().is_some_and(|r| list.contains(r)),
            root: root.as_deref().map(shown),
            folder: real(path).ok().and_then(|p| p.parent().map(shown)),
        })
    })
    .await
}

/// Link a project to the repository it is in, or begin one in its folder. Asks the user.
#[tauri::command]
pub async fn repo_link(window: WebviewWindow, path: String) -> Result<bool> {
    let app = window.app_handle().clone();
    let file = real(Path::new(&path)).map_err(|e| format!("Could not read {path}: {e}"))?;
    let found = root_of(&file);
    let folder = found.clone().or_else(|| file.parent().map(Path::to_path_buf)).ok_or_else(|| Failure::new("other", "The project is not in a folder."))?;
    let question = match found {
        Some(_) => format!("Link this project to the repository in\n\n{}\n\nElectura will make versions of the project file there with git, which may run programs that belong to the repository. Do this only with a repository you trust.", shown(&folder)),
        None => format!("Make a repository in the folder\n\n{}\n\nIt keeps the versions of your project. Only the project file is put into it.", shown(&folder)),
    };
    if !ask::confirm(window, question).await {
        return Ok(false);
    }
    let list = list_file(&app)?;
    blocking(app, move || {
        if found.is_none() {
            Repo::create(Git::find()?, &folder)?;
        }
        agree(&list, &folder, true)?;
        Ok(true)
    })
    .await
}

/// Forget the link. The repository stays as it is.
#[tauri::command]
pub async fn repo_unlink(app: AppHandle, path: String) -> Result<()> {
    match root_of(Path::new(&path)) {
        Some(root) => agree(&list_file(&app)?, &root, false),
        None => Ok(()),
    }
}

/// A repository that was copied to this computer, and the projects in it.
#[derive(Serialize)]
pub struct Copied {
    folder: String,
    projects: Vec<String>,
}

/// Copy a repository into a folder the user picks.
#[tauri::command]
pub async fn repo_copy(app: AppHandle, url: String) -> Result<Option<Copied>> {
    let from: Address = checked_address(&url)?;
    let name: String = from.web.as_deref().unwrap_or(&from.url).rsplit('/').next().unwrap_or_default().chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '-' }).collect();
    let name = name.trim_start_matches(['.', '-']).to_string();
    if name.is_empty() {
        return Err(Failure::new("address", "The address does not end in the name of a repository."));
    }
    let Some(picked) = app.dialog().file().set_title("Folder to put the repository in").blocking_pick_folder() else {
        return Ok(None);
    };
    let into = picked.into_path().map_err(|e| e.to_string())?.join(name);
    let list = list_file(&app)?;
    blocking(app, move || {
        Repo::copy(&Git::find()?, &from.url, &into, sign_in(from.origin.as_deref())?.as_ref())?;
        let root = real(&into).map_err(|e| e.to_string())?;
        agree(&list, &root, true)?;
        Ok(Some(Copied { folder: shown(&root), projects: projects_in(&root) }))
    })
    .await
}

/// Have a repository the user agreed to in `into` as it is now, for reading only.
pub fn follow(from: &Address, into: &Path) -> Result<()> {
    Repo::follow(&Git::find()?, &from.url, into, sign_in(from.origin.as_deref())?.as_ref())
}

#[derive(Serialize)]
pub struct Opened {
    name: String,
    path: String,
    text: String,
}

/// Open a project in a linked repository.
#[tauri::command]
pub async fn repo_open(app: AppHandle, granted: State<'_, Granted>, folder: String, project: String) -> Result<Opened> {
    let path = Path::new(&folder).join(&project);
    let repo = open(&app, &path.to_string_lossy())?;
    let text = repo.on_disk()?;
    granted.add(&path, &text);
    Ok(Opened { name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), path: path.to_string_lossy().into_owned(), text })
}

// ---- working with it ---------------------------------------------------------------------------------------

macro_rules! commands {
    ($($(#[$doc:meta])* $name:ident($repo:ident via $open:ident $(, $arg:ident: $kind:ty)*) -> $out:ty => $body:expr;)*) => {
        $($(#[$doc])*
        #[tauri::command]
        pub async fn $name(app: AppHandle, path: String $(, $arg: $kind)*) -> Result<$out> {
            let handle = app.clone();
            blocking(app, move || { let $repo = $open(&handle, &path)?; $body }).await
        })*
    };
}

commands! {
    repo_history(r via open, count: usize, skip: usize) -> Vec<Version> => r.history(count, skip);
    /// The project as it is on disk.
    repo_disk(r via open) -> String => r.on_disk();
    /// The project in a version.
    repo_read(r via open, id: String) -> Option<String> => r.read(&id);
    repo_author(r via open, name: String, email: String) -> () => r.set_author(&name, &email);
    repo_new_branch(r via open, name: String) -> () => r.new_branch(&name);
    repo_set_remote(r via open, url: String) -> Address => r.set_remote(&url);
    repo_incoming(r via open, branch: Option<String>) -> Incoming => r.incoming(branch.as_deref());
    /// Ask the other repository what is new.
    repo_fetch(r via with_sign_in) -> () => r.fetch();
    /// Send the versions of the branch in use. The page calls this for the Push button and nothing else.
    repo_push(r via with_sign_in) -> () => r.push();
}

/// What Electura last saw in each project file, for after a restart: the window then has the project from
/// before, and another program may have changed the file meanwhile.
struct Seen<'a> {
    granted: State<'a, Granted>,
    list: PathBuf,
}

impl Seen<'_> {
    fn of(app: &AppHandle) -> Result<Seen<'_>> {
        Ok(Seen { granted: app.state::<Granted>(), list: list_file(app)?.with_file_name("seen.json") })
    }
    fn knows(&self, file: &Path, text: &str) -> bool {
        self.granted.knows(file, text) || stored::<BTreeMap<PathBuf, u64>>(&self.list).get(file) == Some(&fingerprint(text))
    }
    fn add(&self, file: &Path, text: &str) {
        self.granted.add(file, text);
        let mut list: BTreeMap<PathBuf, u64> = stored(&self.list);
        if list.insert(file.to_path_buf(), fingerprint(text)) != Some(fingerprint(text)) {
            // Without it Electura asks once too often, that is all.
            let _ = std::fs::write(&self.list, serde_json::to_string(&list).unwrap_or_default());
        }
    }
}

/// How things are; `text` is the project as it is in the window, here and below.
#[tauri::command]
pub async fn repo_status(app: AppHandle, path: String, text: String) -> Result<Status> {
    let handle = app.clone();
    blocking(app, move || {
        let (repo, file) = (open(&handle, &path)?, Path::new(&path));
        let (seen, disk) = (Seen::of(&handle)?, repo.on_disk()?);
        if same_project(&disk, &text) || seen.knows(file, &disk) {
            seen.add(file, &disk);
        }
        repo.status(&text)
    })
    .await
}

/// Do what may write the project file, and remember what is in it now.
async fn writing(app: AppHandle, path: String, work: impl FnOnce(&Repo, &dyn Fn(&str) -> bool) -> Result<String> + Send + 'static) -> Result<String> {
    let handle = app.clone();
    blocking(app, move || {
        let (repo, file, seen) = (open(&handle, &path)?, Path::new(&path), Seen::of(&handle)?);
        let done = work(&repo, &|text| seen.knows(file, text))?;
        seen.add(file, &repo.on_disk()?);
        Ok(done)
    })
    .await
}

/// Keep the project as a version, and return its id. `replace`: the user has seen that the file on disk
/// holds something else and wants it replaced.
#[tauri::command]
pub async fn repo_commit(app: AppHandle, path: String, text: String, message: String, replace: bool) -> Result<String> {
    writing(app, path, move |r, known| r.commit(&text, &message, &|disk| replace || known(disk))).await
}

/// Use another branch; returns the project in it.
#[tauri::command]
pub async fn repo_switch(app: AppHandle, path: String, text: String, name: String) -> Result<String> {
    writing(app, path, move |r, _| r.switch(&text, &name)).await
}

/// Go on to a later version; returns the project in it.
#[tauri::command]
pub async fn repo_forward(app: AppHandle, path: String, text: String, id: String) -> Result<String> {
    writing(app, path, move |r, _| r.forward(&text, &id)).await
}

/// Join another version with this one, with the merged project in `text`; returns the id of the result.
#[tauri::command]
pub async fn repo_merge(app: AppHandle, path: String, mine: String, id: String, head: String, text: String, message: String) -> Result<String> {
    writing(app, path, move |r, _| r.merge(&mine, &id, &head, &text, &message)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repositories_agreed_to_are_kept() {
        let dir = std::env::temp_dir().join(format!("electura-repositories-{}", std::process::id()));
        let file = dir.join("repositories.json");
        let (a, b) = (dir.join("a"), dir.join("b"));
        assert!(agreed(&file).is_empty());
        agree(&file, &a, true).unwrap();
        agree(&file, &b, true).unwrap();
        agree(&file, &a, false).unwrap();
        assert_eq!(agreed(&file), BTreeSet::from([b]));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
