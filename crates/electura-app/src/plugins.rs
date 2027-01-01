//! Plugins: which are installed, what the user agreed to for each, and what they ask for beyond the design.
//!
//! A plugin runs in the page, in a web worker, where it reaches nothing (`electura-plugin`). What goes
//! past the page is done here, and held against the list this module keeps: a request goes to a host
//! that the plugin named and the user agreed to, and a file is one that the user picks in a dialog. The
//! page cannot put anything into that list. It can only ask for a plugin to be installed, and then the
//! user is asked in a dialog of this app, which the page cannot answer.
//!
//! Nothing here comes near the key store: a plugin that needs a key has to ask the user for it itself.

use crate::{ask, git::repo};
use electura_plugin::manifest::{Had, Release};
use electura_plugin::reply::{file_name, Fetch, HEADERS};
use electura_plugin::{module, Manifest, May};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use url::Url;

/// Largest reply to a request of a plugin, and largest file one may read.
const MAX_REPLY: u64 = 16 * 1024 * 1024;
const MAX_FILE: u64 = 32 * 1024 * 1024;
/// What a repository may send before the user is asked. Most send a few kilobytes; one that cannot leave
/// files out sends its last version whole.
const MAX_LOOK: u64 = 20 * 1024 * 1024;
const LOOK_TIME: Duration = Duration::from_secs(60);

/// The list is changed by one at a time.
#[derive(Default)]
pub struct Plugins(Mutex<()>);

// ---- the list --------------------------------------------------------------------------------------------

/// What is kept of a plugin beside its file.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Kept {
    id: String,
    version: String,
    /// What the user agreed to. The file may say what it likes; it gets no more than this.
    may: May,
    enabled: bool,
    /// Where it is from, in words.
    source: String,
    /// The address of its repository, to look for another version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    address: Option<String>,
}

/// A plugin as the page knows it.
#[derive(Serialize, Debug, PartialEq)]
pub struct Shown {
    plugin: Manifest,
    may: May,
    enabled: bool,
    source: String,
    address: Option<String>,
    size: u64,
}

/// The folder with the list and the files.
struct Shelf(PathBuf);

impl Shelf {
    fn of(app: &AppHandle) -> Result<Shelf, String> {
        Ok(Shelf(app.path().app_data_dir().map_err(|e| e.to_string())?.join("plugins")))
    }
    fn read(&self) -> Vec<Kept> {
        std::fs::read_to_string(self.0.join("plugins.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    /// Beside it first, so that a list that is cut short never takes the place of a good one.
    fn write(&self, name: &str, data: &[u8]) -> Result<(), String> {
        let (new, at) = (self.0.join(format!("{name}.new")), self.0.join(name));
        std::fs::create_dir_all(&self.0).and_then(|()| std::fs::write(&new, data)).and_then(|()| std::fs::rename(&new, &at)).map_err(|e| format!("The plugin could not be kept: {e}"))
    }
    fn write_list(&self, list: &[Kept]) -> Result<(), String> {
        self.write("plugins.json", &serde_json::to_vec_pretty(list).unwrap_or_default())
    }
    /// The id comes from a description that was checked: small letters, digits and hyphens. With a word
    /// before it, as Windows has no files of the name `con` or `nul`.
    fn name(id: &str) -> String {
        format!("plugin-{id}.wasm")
    }
    fn file(&self, id: &str) -> PathBuf {
        self.0.join(Shelf::name(id))
    }
    fn kept(&self, id: &str) -> Option<Kept> {
        self.read().into_iter().find(|k| k.id == id)
    }
    fn code(&self, id: &str) -> Result<Vec<u8>, String> {
        self.kept(id).and_then(|k| std::fs::read(self.file(&k.id)).ok()).ok_or_else(|| "The file of this plugin is not there any more. Install it again.".into())
    }
    fn list(&self) -> Vec<Shown> {
        let shown = |k: Kept| {
            let data = std::fs::read(self.file(&k.id)).ok()?;
            let plugin = module::open(&data).ok()?.manifest;
            (plugin.id == k.id).then(|| Shown { may: plugin.may.within(&k.may), plugin, enabled: k.enabled, source: k.source, address: k.address, size: data.len() as u64 })
        };
        self.read().into_iter().filter_map(shown).collect()
    }
    fn change(&self, id: &str, change: impl FnOnce(&mut Kept)) -> Result<(), String> {
        let mut list = self.read();
        change(list.iter_mut().find(|k| k.id == id).ok_or("This plugin is not installed.")?);
        self.write_list(&list)
    }
    fn remove(&self, id: &str) -> Result<(), String> {
        let mut list = self.read();
        let Some(at) = list.iter().position(|k| k.id == id) else { return Ok(()) };
        // From the list first: without a place in it, a plugin may do nothing.
        list.remove(at);
        self.write_list(&list)?;
        let _ = std::fs::remove_file(self.file(id));
        Ok(())
    }
    /// Keep a plugin that the user agreed to.
    fn take(&self, new: &Offer) -> Result<String, String> {
        let m = &new.manifest;
        // The permissions of an earlier version end before its file is replaced.
        let mut list: Vec<Kept> = self.read().into_iter().filter(|k| k.id != m.id).collect();
        self.write_list(&list)?;
        self.write(&Shelf::name(&m.id), &new.data)?;
        list.push(Kept { id: m.id.clone(), version: m.version.clone(), may: m.may.clone(), enabled: true, source: new.source.clone(), address: new.address.clone() });
        self.write_list(&list)?;
        Ok(m.id.clone())
    }
    /// What a plugin may do now: nothing when it is not installed or switched off.
    fn may(&self, id: &str) -> Result<May, String> {
        self.kept(id).filter(|k| k.enabled).map(|k| k.may).ok_or_else(|| "This plugin is not installed or is switched off.".into())
    }
    fn question(&self, m: &Manifest, source: &str, size: u64) -> String {
        let had = self.kept(&m.id).map(|k| Had { version: k.version, source: k.source, may: k.may });
        m.question(source, size, had.as_ref())
    }
}

/// A plugin that could be installed.
struct Offer {
    data: Vec<u8>,
    manifest: Manifest,
    source: String,
    address: Option<String>,
}

impl Offer {
    fn new(data: Vec<u8>, source: String) -> Result<Offer, String> {
        let manifest = module::open(&data).map_err(|e| format!("This is not a plugin that can be installed: {e}."))?.manifest;
        Ok(Offer { data, manifest, source, address: None })
    }
}

/// Work that may take a while, away from the window.
async fn aside<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

/// Something with the list, one at a time.
async fn blocking<T: Send + 'static>(app: &AppHandle, work: impl FnOnce(&Shelf) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let app = app.clone();
    aside(move || {
        let plugins = app.state::<Plugins>();
        let _one = plugins.0.lock().unwrap_or_else(|e| e.into_inner());
        work(&Shelf::of(&app)?)
    })
    .await
}

/// Ask the user about a plugin that is here already, and keep it.
async fn settle(window: WebviewWindow, offer: Offer) -> Result<Option<String>, String> {
    let app = window.app_handle().clone();
    let question = Shelf::of(&app)?.question(&offer.manifest, &offer.source, offer.data.len() as u64);
    if !ask::confirm(window, question).await {
        return Ok(None);
    }
    blocking(&app, move |shelf| shelf.take(&offer)).await.map(Some)
}

// ---- commands of the page --------------------------------------------------------------------------------

#[tauri::command]
pub async fn plugins_list(app: AppHandle) -> Result<Vec<Shown>, String> {
    blocking(&app, |shelf| Ok(shelf.list())).await
}

/// The file of a plugin.
#[tauri::command]
pub async fn plugin_code(app: AppHandle, id: String) -> Result<Response, String> {
    blocking(&app, move |shelf| Ok(Response::new(shelf.code(&id)?))).await
}

#[tauri::command]
pub async fn plugin_install_file(window: WebviewWindow) -> Result<Option<String>, String> {
    let Some(picked) = window.dialog().file().add_filter("Electura plugin", &["wasm"]).blocking_pick_file() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let data = read_at_most(&path, module::MOST_BYTES as u64)?;
    settle(window, Offer::new(data, format!("the file {}", plain(&name)))?).await
}

/// One of the examples that are built into the app, beside the interface.
#[tauri::command]
pub async fn plugin_install_example(window: WebviewWindow, name: String) -> Result<Option<String>, String> {
    if name.is_empty() || !name.bytes().all(|c| c.is_ascii_lowercase() || c == b'-') {
        return Err("There is no such example.".into());
    }
    let asset = window.app_handle().asset_resolver().get(format!("core/plugins/{name}.wasm")).ok_or("There is no such example.")?;
    settle(window, Offer::new(asset.bytes, "the examples of Electura".into())?).await
}

/// Look at a repository, ask the user, and only then get the plugin.
#[tauri::command]
pub async fn plugin_install_address(window: WebviewWindow, address: String) -> Result<Option<String>, String> {
    let (url, version) = split_address(&address)?;
    let app = window.app_handle().clone();
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    let look = aside(move || Look::at(repo::Git::find().map_err(|e| e.message)?, &dir, &url, version.as_deref(), "https")).await?;
    let question = Shelf::of(&app)?.question(&look.release.plugin, &look.source, look.release.size);
    if !ask::confirm(window, question).await {
        return Ok(None);
    }
    let mut offer = aside(move || look.get()).await?;
    offer.address = Some(address.trim().to_string());
    blocking(&app, move |shelf| shelf.take(&offer)).await.map(Some)
}

#[tauri::command]
pub async fn plugin_enable(app: AppHandle, id: String, enabled: bool) -> Result<(), String> {
    blocking(&app, move |shelf| shelf.change(&id, |k| k.enabled = enabled)).await
}

#[tauri::command]
pub async fn plugin_remove(app: AppHandle, id: String) -> Result<(), String> {
    blocking(&app, move |shelf| shelf.remove(&id)).await
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Reply {
    status: u16,
    body: String,
}

/// A request of a plugin, to a host it may reach.
#[tauri::command]
pub async fn plugin_fetch(app: AppHandle, id: String, request: Fetch) -> Result<Reply, String> {
    let may = Shelf::of(&app)?.may(&id)?;
    let url = permitted(&request.url, &may)?;
    aside(move || send(&url, &request)).await
}

/// Save a text where the user picks. Returns the name of the file, without its folder.
#[tauri::command]
pub async fn plugin_save(app: AppHandle, id: String, name: String, text: String) -> Result<Option<String>, String> {
    if !Shelf::of(&app)?.may(&id)?.files {
        return Err("This plugin may not save files.".into());
    }
    let name = file_name(&name)?;
    let ext = name.rsplit('.').next().unwrap_or("txt").to_string();
    let Some(picked) = app.dialog().file().set_file_name(&name).add_filter("File", &[&ext]).blocking_save_file() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("The file could not be saved: {e}"))?;
    Ok(path.file_name().map(|n| n.to_string_lossy().into_owned()))
}

#[derive(Serialize)]
pub struct Opened {
    name: String,
    text: String,
}

/// Read a text file the user picks. The plugin learns its name and not where it is.
#[tauri::command]
pub async fn plugin_open(app: AppHandle, id: String, title: String, extensions: Vec<String>) -> Result<Option<Opened>, String> {
    if !Shelf::of(&app)?.may(&id)?.files {
        return Err("This plugin may not open files.".into());
    }
    let ext: Vec<&str> = extensions.iter().map(String::as_str).collect();
    let Some(picked) = app.dialog().file().add_filter(plain(&title), &ext).blocking_pick_file() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let text = String::from_utf8(read_at_most(&path, MAX_FILE)?).map_err(|_| "This is not a text file.".to_string())?;
    Ok(Some(Opened { name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), text }))
}

fn read_at_most(path: &Path, most: u64) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(most + 1).read_to_end(&mut data)).map_err(|e| format!("The file could not be read: {e}"))?;
    if data.len() as u64 > most {
        return Err(format!("The file is larger than {} MB.", most / 1024 / 1024));
    }
    Ok(data)
}

/// A name of a file as it may stand in a question: on one line, and not too long.
fn plain(name: &str) -> String {
    name.chars().filter(|c| !c.is_control() && !matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}')).take(80).collect()
}

// ---- requests -----------------------------------------------------------------------------------------------

/// The address of a request, when the plugin may reach it: encrypted, at the usual port, at a host that
/// the user agreed to.
fn permitted(url: &str, may: &May) -> Result<Url, String> {
    let url = Url::parse(url).map_err(|_| "This is not a web address.".to_string())?;
    let host = url.host_str().unwrap_or_default();
    if url.scheme() != "https" || url.port().is_some() || !url.username().is_empty() || url.password().is_some() {
        return Err("A plugin may only use addresses that begin with https:// and have no name or port in them.".into());
    }
    if !may.reaches(host) {
        return Err(format!("This plugin may not reach {host}."));
    }
    Ok(url)
}

fn send(url: &Url, request: &Fetch) -> Result<Reply, String> {
    let host = url.host_str().unwrap_or_default();
    // Another address could be at another host, so the request is not sent on.
    let agent = ureq::AgentBuilder::new().redirects(0).timeout_connect(Duration::from_secs(15)).timeout(Duration::from_secs(60)).build();
    let mut call = if request.body.is_some() { agent.post(url.as_str()) } else { agent.get(url.as_str()) };
    call = call.set("user-agent", "Electura");
    for (name, value) in &request.headers {
        if !HEADERS.contains(&name.to_ascii_lowercase().as_str()) {
            return Err(format!("The header '{}' is not allowed.", name.escape_debug()));
        }
        call = call.set(name, value);
    }
    let result = match &request.body {
        Some(body) => call.send_string(body),
        None => call.call(),
    };
    let response = match result {
        Ok(r) | Err(ureq::Error::Status(_, r)) => r,
        Err(ureq::Error::Transport(t)) => return Err(format!("{host} cannot be reached: {}", t.kind())),
    };
    let status = response.status();
    if (300..400).contains(&status) {
        return Err(format!("{host} points to another address, which plugins do not follow."));
    }
    let mut body = Vec::new();
    response.into_reader().take(MAX_REPLY + 1).read_to_end(&mut body).map_err(|e| format!("The reply of {host} broke off: {e}"))?;
    if body.len() as u64 > MAX_REPLY {
        return Err(format!("The reply of {host} is too large."));
    }
    Ok(Reply { status, body: String::from_utf8_lossy(&body).into_owned() })
}

// ---- repositories -------------------------------------------------------------------------------------------

/// The address of a repository, and after `#` the branch or tag to take instead of the newest version.
fn split_address(text: &str) -> Result<(String, Option<String>), String> {
    let (url, version) = text.trim().split_once('#').map_or((text.trim(), None), |(u, v)| (u, Some(v.to_string())));
    let at = repo::checked_address(url).map_err(|e| e.message)?;
    if !at.url.starts_with("https://") {
        return Err("The address has to start with https://.".into());
    }
    if version.as_ref().is_some_and(|v| v.is_empty() || v.len() > 100 || v.starts_with(['-', '.', '/']) || v.contains("..") || !v.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_./".contains(&c))) {
        return Err("After # goes the name of a branch or tag.".into());
    }
    Ok((at.url, version))
}

/// A folder that is gone when it is not needed any more.
struct Folder(PathBuf);

impl Folder {
    fn new(within: &Path) -> Result<Folder, String> {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let dir = within.join(format!("plugin-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(within).and_then(|()| std::fs::create_dir(&dir)).map_err(|e| format!("There is no place for the plugin: {e}"))?;
        Ok(Folder(dir))
    }
    fn size(&self) -> u64 {
        fn of(dir: &Path) -> u64 {
            let Ok(list) = std::fs::read_dir(dir) else { return 0 };
            list.flatten().filter_map(|e| Some((e.metadata().ok()?, e.path()))).map(|(m, p)| if m.is_dir() { of(&p) } else { m.len() }).sum()
        }
        of(&self.0)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A repository that was looked at: what it says it has, at one commit. The plugin itself is not here.
struct Look {
    git: repo::Git,
    folder: Folder,
    /// The kind of address git may use.
    protocol: &'static str,
    commit: String,
    release: Release,
    source: String,
}

impl Look {
    /// Ask a repository for its newest version, or a named one, without its larger files. Git only
    /// carries here: nothing of the repository is laid out as files, and nothing in it is run.
    fn at(git: repo::Git, within: &Path, url: &str, version: Option<&str>, protocol: &'static str) -> Result<Look, String> {
        let folder = Folder::new(within)?;
        let what = "Looking at the repository";
        let run = |args: &[&str]| watched(&git, &folder, args, protocol, false, what);
        run(&["init", "--quiet", "--bare", "--template=", "."])?;
        run(&["remote", "add", "origin", url])?;
        run(&["fetch", "--quiet", "--depth=1", "--no-tags", "--filter=blob:limit=65536", "--end-of-options", "origin", version.unwrap_or("HEAD")])?;
        let commit = String::from_utf8_lossy(&run(&["rev-parse", "--verify", "FETCH_HEAD^{commit}"])?).trim().to_string();
        let name = format!("{commit}:{}", Release::NAME);
        let text = run(&["cat-file", "blob", &name]).map_err(|_| format!("This repository has no plugin for Electura: there is no small file {} in it.", Release::NAME))?;
        let release = Release::read(&text).map_err(|e| format!("The plugin in this repository cannot be installed: {e}."))?;
        let source = format!("{url}{} (commit {})", version.map(|v| format!(", {v}")).unwrap_or_default(), &commit[..commit.len().min(10)]);
        Ok(Look { git, folder, protocol, commit, release, source })
    }

    /// Get the plugin, from the same commit, and hold it against what was said about it.
    fn get(self) -> Result<Offer, String> {
        let name = format!("{}:{}", self.commit, self.release.file);
        let data = watched(&self.git, &self.folder, &["cat-file", "blob", &name], self.protocol, true, "Getting the plugin")?;
        let offer = Offer::new(data, self.source)?;
        self.release.fits(offer.data.len() as u64, &offer.manifest).map_err(|e| format!("The plugin was not installed: {e}."))?;
        Ok(offer)
    }
}

/// Run git and give what it prints; end it when it takes too long or brings too much. `more`: it may get
/// what is missing from where the rest came from.
fn watched(git: &repo::Git, folder: &Folder, args: &[&str], protocol: &str, more: bool, what: &str) -> Result<Vec<u8>, String> {
    let mut command = git.command(&folder.0, args, None);
    command.env("GIT_ALLOW_PROTOCOL", protocol);
    if !more {
        command.env("GIT_NO_LAZY_FETCH", "1");
    }
    let mut child = command.spawn().map_err(|e| format!("git cannot be started: {e}"))?;
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let out = std::thread::spawn(move || {
        let mut data = Vec::new();
        let _ = out.map(|o| o.take(module::MOST_BYTES as u64 + 1).read_to_end(&mut data));
        data
    });
    let err = std::thread::spawn(move || {
        let mut text = Vec::new();
        if let Some(mut e) = err {
            let _ = e.by_ref().take(65536).read_to_end(&mut text);
            let _ = std::io::copy(&mut e, &mut std::io::sink());
        }
        String::from_utf8_lossy(&text).into_owned()
    });
    let began = Instant::now();
    let mut wait = Duration::from_millis(5);
    let (ok, problem) = loop {
        match child.try_wait() {
            Ok(Some(status)) => break (status.success(), None),
            Err(e) => break (false, Some(format!("git broke off: {e}"))),
            Ok(None) => {}
        }
        let problem = if began.elapsed() > LOOK_TIME { Some("it took too long") } else if folder.size() > MAX_LOOK { Some("the repository sends too much") } else { None };
        if let Some(p) = problem {
            let _ = child.kill();
            let _ = child.wait();
            break (false, Some(format!("{what} was stopped: {p}.")));
        }
        std::thread::sleep(wait);
        wait = (wait * 2).min(Duration::from_millis(200));
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    match problem {
        Some(p) => Err(p),
        None if ok => Ok(out),
        None => Err(repo::explained(&err, what).message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::process::Command;

    fn place() -> Folder {
        Folder::new(&std::env::temp_dir()).unwrap()
    }

    /// The smallest module that has what a plugin needs, with this description in it.
    fn plugin(version: &str, may: serde_json::Value) -> Vec<u8> {
        let bare = b"\0asm\x01\0\0\0\x01\x0c\x02\x60\x01\x7f\x01\x7f\x60\x02\x7f\x7f\x01\x7f\x03\x03\x02\0\x01\x05\x03\x01\0\x01\x07\x1f\x03\x06memory\x02\0\x08el_alloc\0\0\x07el_call\0\x01\x0a\x0b\x02\x04\0\x41\0\x0b\x04\0\x41\0\x0b";
        let about = json!({ "protocol": 1, "id": "test", "name": "Test", "version": version, "about": "For tests.", "may": may, "commands": [{ "id": "go", "title": "Go" }] });
        module::pack(bare, about.to_string().as_bytes()).unwrap()
    }
    fn offer(version: &str, may: serde_json::Value) -> Offer {
        Offer::new(plugin(version, may), "the file test.wasm".into()).unwrap()
    }

    #[test]
    fn a_plugin_gets_what_was_agreed_to_and_no_more() {
        let dir = place();
        let shelf = Shelf(dir.0.join("plugins"));
        assert!(shelf.list().is_empty() && shelf.may("test").is_err());
        assert_eq!(shelf.take(&offer("1.0.0", json!({ "read": true }))).unwrap(), "test");
        assert!(shelf.may("test").unwrap().read && !shelf.may("test").unwrap().files);
        // Someone puts another file in its place that wants more.
        std::fs::write(shelf.file("test"), plugin("1.0.0", json!({ "read": true, "files": true, "network": ["example.com"] }))).unwrap();
        let shown = &shelf.list()[0];
        assert!(shown.plugin.may.files && !shown.may.files && shown.may.network.is_empty() && !shelf.may("test").unwrap().reaches("example.com"));
        // Or one that is no plugin, or another one.
        std::fs::write(shelf.file("test"), b"x").unwrap();
        assert!(shelf.list().is_empty());
    }

    #[test]
    fn switched_off_or_removed_it_may_do_nothing() {
        let dir = place();
        let shelf = Shelf(dir.0.clone());
        shelf.take(&offer("1.0.0", json!({ "files": true }))).unwrap();
        shelf.change("test", |k| k.enabled = false).unwrap();
        assert!(shelf.may("test").is_err() && !shelf.list()[0].enabled);
        shelf.change("test", |k| k.enabled = true).unwrap();
        assert!(shelf.may("test").unwrap().files);
        shelf.remove("test").unwrap();
        assert!(shelf.may("test").is_err() && shelf.list().is_empty() && !shelf.file("test").exists());
        assert!(shelf.change("test", |_| {}).is_err() && shelf.remove("../other").is_ok());
    }

    #[test]
    fn an_update_is_asked_about_with_what_is_new() {
        let dir = place();
        let shelf = Shelf(dir.0.clone());
        shelf.take(&offer("1.0.0", json!({ "read": true }))).unwrap();
        let new = offer("1.1.0", json!({ "read": true, "network": ["example.com"] }));
        let q = shelf.question(&new.manifest, &new.source, new.data.len() as u64);
        assert!(q.contains("version 1.0.0, by version 1.1.0") && q.contains("NEW, you have not agreed") && q.contains("example.com"), "{q}");
        assert!(!shelf.may("test").unwrap().reaches("example.com"), "asking gives nothing");
        shelf.take(&new).unwrap();
        assert!(shelf.may("test").unwrap().reaches("example.com") && shelf.read().len() == 1);
    }

    #[test]
    fn requests_go_to_agreed_hosts_only() {
        let may: May = serde_json::from_value(json!({ "network": ["api.example.com"] })).unwrap();
        permitted("https://api.example.com/v1?q=1", &may).unwrap();
        for bad in ["http://api.example.com/", "https://example.com/", "https://api.example.com.evil.example/", "https://api.example.com:8443/", "https://api.example.com@evil.example/", "https://me:pw@api.example.com/",
            "https://evil.example/#api.example.com", "https://evil.example\\@api.example.com/", "file:///etc/passwd", "https://127.0.0.1/", "x"]
        {
            assert!(permitted(bad, &may).is_err(), "{bad}");
        }
        assert!(permitted("https://api.example.com/", &May::default()).is_err());
    }

    #[test]
    fn a_reply_comes_back_and_a_detour_is_not_followed() {
        let serve = |reply: &'static str| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url: Url = format!("http://127.0.0.1:{}/x", listener.local_addr().unwrap().port()).parse().unwrap();
            let seen = std::thread::spawn(move || {
                use std::io::{BufRead, BufReader, Write};
                let (mut s, _) = listener.accept().unwrap();
                let head: String = BufReader::new(s.try_clone().unwrap()).lines().map_while(Result::ok).take_while(|l| !l.is_empty()).map(|l| l + "\n").collect();
                let _ = s.write_all(reply.as_bytes());
                crate::net::hang_up(&s);
                head.to_lowercase()
            });
            (url, seen)
        };
        let get = |headers: &[(&str, &str)]| Fetch { url: String::new(), body: None, headers: headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect() };
        let (url, seen) = serve("HTTP/1.1 404 Not Found\r\nconnection: close\r\n\r\nnothing µ");
        assert_eq!(send(&url, &get(&[("accept", "text/csv")])), Ok(Reply { status: 404, body: "nothing µ".into() }), "the plugin sees what the service said");
        let head = seen.join().unwrap();
        assert!(head.contains("accept: text/csv") && !head.contains("cookie") && !head.contains("authorization"), "{head}");
        let (url, _seen) = serve("HTTP/1.1 302 Found\r\nlocation: https://evil.example/\r\nconnection: close\r\n\r\n");
        assert!(send(&url, &get(&[])).unwrap_err().contains("another address"));
        assert!(send(&url, &get(&[("host", "x")])).unwrap_err().contains("not allowed"));
    }

    #[test]
    fn addresses_of_repositories_are_checked() {
        assert_eq!(split_address(" https://github.com/owner/name ").unwrap(), ("https://github.com/owner/name".into(), None));
        assert_eq!(split_address("https://github.com/owner/name#v1.2").unwrap().1.unwrap(), "v1.2");
        for bad in ["http://localhost/owner/name", "git@github.com:owner/name", "ssh://git@github.com/owner/name", "https://me:pw@github.com/a/b", "ext::sh -c x", "--upload-pack=x", "file:///tmp/x", "/tmp/x", "https://github.com/a/b#--x", "https://github.com/a/b#a b", "https://github.com/a/b#"] {
            assert!(split_address(bad).is_err(), "{bad}");
        }
    }

    /// A repository with a plugin and its description in it, and a git that sees no settings of this computer.
    fn repository(dir: &Folder, files: &[(&str, Vec<u8>)]) -> (String, repo::Git) {
        let program = repo::find_git().expect("git is needed for this test");
        let hub = dir.0.join("hub");
        std::fs::create_dir(&hub).unwrap();
        std::fs::write(dir.0.join("empty"), "").unwrap();
        let env: Vec<(String, String)> = [("GIT_CONFIG_GLOBAL", dir.0.join("empty").to_string_lossy().into_owned()), ("GIT_CONFIG_NOSYSTEM", "1".into())].map(|(k, v)| (k.to_string(), v)).to_vec();
        for (name, data) in files {
            std::fs::write(hub.join(name), data).unwrap();
        }
        let git = |args: &[&str]| assert!(Command::new(&program).current_dir(&hub).args(args).envs(env.clone()).output().unwrap().status.success(), "{args:?}");
        git(&["init", "--quiet", "--initial-branch=main"]);
        for (k, v) in [("user.name", "Test"), ("user.email", "test@example.com"), ("uploadpack.allowFilter", "true"), ("uploadpack.allowAnySHA1InWant", "true"), ("core.autocrlf", "false")] {
            git(&["config", k, v]);
        }
        git(&["add", "."]);
        git(&["commit", "--quiet", "-m", "One"]);
        git(&["tag", "v1"]);
        let url = Url::from_directory_path(&hub).unwrap().to_string();
        (url.trim_end_matches('/').to_string(), repo::Git::with(program, env))
    }
    fn description(data: &[u8], change: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
        let mut v = json!({ "file": "test.wasm", "size": data.len(), "plugin": module::open(data).unwrap().manifest });
        change(&mut v);
        v.to_string().into_bytes()
    }
    /// So large that it is left out when a repository is only looked at.
    fn large(may: serde_json::Value) -> Vec<u8> {
        let small = plugin("1.0.0", may);
        // A section for other programs that does nothing.
        let mut out = small.clone();
        out.extend_from_slice(&[0, 0x80, 0x80, 0x08, 1, b'x']);
        out.extend((0..(0x20000 - 2)).map(|i: u32| (i.wrapping_mul(2_654_435_761) >> 13) as u8));
        out
    }

    #[test]
    fn a_repository_is_looked_at_before_the_plugin_is_fetched() {
        let dir = place();
        let data = large(json!({ "read": true }));
        let (url, git) = repository(&dir, &[("test.wasm", data.clone()), (Release::NAME, description(&data, |_| {}))]);
        for version in [None, Some("v1"), Some("main")] {
            let look = Look::at(git.clone(), &dir.0, &url, version, "file").unwrap();
            assert_eq!((look.release.size, look.release.plugin.version.as_str()), (data.len() as u64, "1.0.0"));
            assert!(look.source.contains("commit ") && look.source.contains(&url));
            assert!(look.folder.size() < 64 * 1024, "the plugin is not here yet: {} bytes", look.folder.size());
            let at = look.folder.0.clone();
            let offer = look.get().unwrap();
            assert!(offer.data == data && offer.manifest.may.read);
            assert!(!at.exists(), "nothing stays behind");
        }
        let gone = Look::at(git.clone(), &dir.0, &url, Some("v9"), "file").err().unwrap();
        assert!(gone.contains("did not work"), "{gone}");
        assert!(Look::at(git, &dir.0, &url, None, "https").is_err(), "only the kind of address that was allowed");
    }

    #[test]
    fn a_plugin_that_is_not_what_was_said_is_not_installed() {
        let data = large(json!({ "read": true, "files": true }));
        let less = |v: &mut serde_json::Value| v["plugin"]["may"]["files"] = json!(false);
        let smaller = |v: &mut serde_json::Value| v["size"] = json!(1000);
        let other = |v: &mut serde_json::Value| v["file"] = json!("notes.wasm");
        for (i, change) in [&less as &dyn Fn(&mut serde_json::Value), &smaller, &other].into_iter().enumerate() {
            let dir = place();
            let (url, git) = repository(&dir, &[("test.wasm", data.clone()), ("notes.wasm", b"hello".to_vec()), (Release::NAME, description(&data, change))]);
            let e = Look::at(git, &dir.0, &url, None, "file").unwrap().get().err().unwrap();
            assert!(e.contains(if i == 2 { "not a plugin" } else { "was not installed" }), "{e}");
        }
        let dir = place();
        let (url, git) = repository(&dir, &[("README.md", b"x".to_vec())]);
        assert!(Look::at(git, &dir.0, &url, None, "file").err().unwrap().contains("no plugin for Electura"));
    }
}
