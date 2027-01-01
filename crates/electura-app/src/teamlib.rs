//! The library of a company or team: where it is, and getting its files for the page.
//!
//! The page does not name a place. The user picks one in a dialog of this app, or agrees to an address in
//! one, which the page cannot answer; the page then asks for what is there. A new place is tried first: it takes the place of the one in use when the page
//! has found parts in it and says so ([`team_keep`]). What the files mean is for the core; the last copy
//! of the library is kept by the page. Of a git repository there is a copy with the data of the app, for
//! reading only.
//!
//! The token for a web service is in the key store of the system, by the address it was entered for. It is
//! added to requests here, and those go nowhere but below that address.

use crate::files::{file_name, fingerprint, walk};
use crate::git::{self, Failure};
use crate::ask;
use crate::keys::{blocking, origin, System, Vault};
use electura_fab::base64;
use electura_parts::team::{folder::DATABASES, service};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

/// Largest database.
const LARGEST_DATABASE: u64 = 64_000_000;
/// Files of a library that hold text.
const TEXTS: [&str; 4] = ["csv", "kicad_sym", "kicad_mod", "kicad_dbl"];
/// SQLite keeps an offer to go back in `-journal` while it writes; it begins so.
const WRITING: [u8; 8] = [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Source {
    Folder { path: PathBuf },
    Git { url: String },
    /// An SQLite file, or the file by which KiCad finds one beside it.
    Database { path: PathBuf },
    /// A web service in the format of KiCad's HTTP libraries, with the version at the end.
    Web { url: String },
}

impl Source {
    fn shown(&self) -> Shown {
        match self {
            Source::Folder { path } => Shown { kind: "folder", place: path.to_string_lossy().into_owned() },
            Source::Git { url } => Shown { kind: "git", place: url.clone() },
            Source::Database { path } => Shown { kind: "database", place: path.to_string_lossy().into_owned() },
            Source::Web { url } => Shown { kind: "web", place: url.clone() },
        }
    }
}

impl Source {
    fn origin(&self) -> Option<String> {
        match self {
            Source::Web { url } => origin(url).ok().map(|o| o.1),
            _ => None,
        }
    }
}

/// What the page is told of a source.
#[derive(Serialize, Debug, PartialEq)]
pub struct Shown {
    kind: &'static str,
    place: String,
}

pub struct Team {
    /// A source that is being tried.
    next: Mutex<Option<Source>>,
    working: Mutex<()>,
    service: Service,
}

impl Default for Team {
    fn default() -> Self {
        Team { next: Mutex::default(), working: Mutex::default(), service: Service::new(Box::new(System)) }
    }
}

impl Team {
    fn next(&self) -> std::sync::MutexGuard<'_, Option<Source>> {
        self.next.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Delete the token of a source that is left, unless one that stays is at the same address.
    fn leave(&self, left: Option<Source>, stays: Option<&Source>) -> Result<(), String> {
        match left {
            Some(Source::Web { url }) if stays.and_then(Source::origin) != origin(&url).ok().map(|o| o.1) => self.service.set(&url, None),
            _ => Ok(()),
        }
    }
}

/// Try a source. One that was tried before and did not come into use is left.
async fn try_out(app: AppHandle, source: Source) -> Result<Shown, String> {
    let (shown, file) = (source.shown(), kept_file(&app)?);
    blocking(move || {
        let team = app.state::<Team>();
        let before = team.next().replace(source.clone());
        if before.as_ref().and_then(Source::origin) != source.origin() {
            team.leave(before, kept(&file).as_ref())?;
        }
        Ok(shown)
    })
    .await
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

/// Where the copies of repositories are.
fn copies(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("teamlib"))
}

fn copy_name(url: &str) -> String {
    format!("{:016x}", fingerprint(url))
}

/// Delete the copies but the one of `source`.
fn tidy(copies: &Path, source: Option<&Source>) {
    let needed = match source {
        Some(Source::Git { url }) => copy_name(url),
        _ => String::new(),
    };
    for e in std::fs::read_dir(copies).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy() != needed {
            // One that stays takes room, and is in nobody's way.
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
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
        "database" => dialog.set_title("Database of the library").add_filter("SQLite or KiCad database library", &[&DATABASES[..], &["kicad_dbl"]].concat()).blocking_pick_file(),
        _ => return Err("This is no kind of library.".into()),
    };
    let Some(picked) = picked else { return Ok(None) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let source = if kind == "folder" { Source::Folder { path } } else { Source::Database { path } };
    try_out(app, source).await.map(Some)
}

/// Ask the user if the library may be fetched from an address. `None` when it may not.
#[tauri::command]
pub async fn team_address(window: WebviewWindow, kind: String, address: String) -> Result<Option<Shown>, String> {
    let app = window.app_handle().clone();
    let (source, question) = match kind.as_str() {
        "git" => {
            let url = git::checked_address(&address).map_err(|f| f.message)?.url;
            let question = format!("Fetch the library of your company or team from the git repository\n\n{url}\n\nElectura only reads it. It keeps a copy on this computer.");
            (Source::Git { url }, question)
        }
        "web" => {
            let url = service::address(&address)?;
            let (_, origin) = origin(&url)?;
            let question = format!("Fetch the library of your company or team from the web service\n\n{url}\n\nElectura does not know {origin}. Allow it only if you trust it. A token you enter for it goes there and nowhere else.");
            (Source::Web { url }, question)
        }
        _ => return Err("This is no kind of library.".into()),
    };
    if !ask::confirm(window, question).await {
        return Ok(None);
    }
    try_out(app, source).await.map(Some)
}

/// Use the source that was tried from now on.
#[tauri::command]
pub async fn team_keep(app: AppHandle) -> Result<(), String> {
    let source = source(&app, true)?;
    let before = kept(&kept_file(&app)?);
    keep(&kept_file(&app)?, &source)?;
    *app.state::<Team>().next() = None;
    let copies = copies(&app)?;
    blocking(move || {
        tidy(&copies, Some(&source));
        app.state::<Team>().leave(before, Some(&source))
    })
    .await
}

/// Use no library any more. What is at its place stays as it is.
#[tauri::command]
pub async fn team_forget(app: AppHandle) -> Result<(), String> {
    let (copies, file) = (copies(&app)?, kept_file(&app)?);
    blocking(move || {
        let team = app.state::<Team>();
        let tried = team.next().take();
        team.leave(tried, None)?;
        team.leave(kept(&file), None)?;
        tidy(&copies, None);
        match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Could not forget the library: {e}")),
            _ => Ok(()),
        }
    })
    .await
}

// ---- its files ------------------------------------------------------------------------------------------------

/// The files of a library by their path from the folder's own name on.
#[derive(Serialize, Debug, Default, PartialEq)]
pub struct Files {
    /// The name of the folder.
    name: String,
    texts: BTreeMap<String, String>,
    /// As base64: databases, and text that is not UTF-8, for the page to make sense of.
    data: BTreeMap<String, String>,
}

impl Files {
    fn add(&mut self, name: String, path: &Path) -> Result<(), String> {
        if DATABASES.contains(&ending(&name).as_str()) {
            let (data, newer) = database(path)?;
            self.data.extend(newer.map(|n| (format!("{name}-wal"), base64::encode(&n))));
            self.data.insert(name, base64::encode(&data));
            return Ok(());
        }
        match String::from_utf8(std::fs::read(path).map_err(|e| format!("Could not read {name}: {e}"))?) {
            Ok(text) => drop(self.texts.insert(name, text)),
            Err(e) => drop(self.data.insert(name, base64::encode(e.as_bytes()))),
        }
        Ok(())
    }

    /// The same under the name people know the folder by.
    fn named(self, name: String) -> Files {
        let under = |path: String| path.split_once('/').map_or(path.clone(), |(_, inside)| format!("{name}/{inside}"));
        Files { texts: self.texts.into_iter().map(|(p, t)| (under(p), t)).collect(), data: self.data.into_iter().map(|(p, d)| (under(p), d)).collect(), name: name.clone() }
    }
}

/// Is this a file of a library? Hidden folders, such as that of git, are left alone.
fn belongs(path: &str, folder: bool) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let known = || [&TEXTS[..], DATABASES].concat().contains(&ending(name).as_str());
    !name.starts_with('.') && (folder || name == "library.json" || known())
}

fn ending(path: &str) -> String {
    path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// A database and what stands in the `-wal` file beside it, both of one moment: another program may be
/// writing it.
fn database(path: &Path) -> Result<(Vec<u8>, Option<Vec<u8>>), String> {
    let beside = |end: &str| PathBuf::from(format!("{}{end}", path.display()));
    let seen = || [path.to_path_buf(), beside("-wal")].map(|p| p.metadata().ok().map(|m| (m.len(), m.modified().ok())));
    let writing = || std::fs::File::open(beside("-journal")).is_ok_and(|f| { let mut head = Vec::new(); f.take(8).read_to_end(&mut head).is_ok() && head == WRITING });
    for _ in 0..5 {
        let before = seen();
        if before.iter().flatten().map(|(n, _)| n).sum::<u64>() > LARGEST_DATABASE {
            return Err(format!("{} is too large to be read.", file_name(path)));
        }
        if !writing() {
            let data = std::fs::read(path).map_err(|e| format!("Could not read {}: {e}", file_name(path)))?;
            let newer = std::fs::read(beside("-wal")).ok().filter(|d| !d.is_empty());
            if before == seen() && !writing() {
                return Ok((data, newer));
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(format!("{} is being written by another program. Try again in a moment.", file_name(path)))
}

fn in_folder(dir: &Path) -> Result<Files, String> {
    chosen(dir, &belongs)
}

/// The library with this database: that file, with what belongs to it in its folder.
fn with_database(path: &Path) -> Result<Files, String> {
    let (dir, file) = (path.parent().ok_or("This is not a file.")?, file_name(path));
    let described = ending(&file) == "kicad_dbl";
    chosen(dir, &|inside, folder| {
        let way: Vec<&str> = inside.split('/').skip(1).collect();
        belongs(inside, folder)
            && match way[..] {
                [name] if folder => matches!(name, "symbols" | "footprints"),
                [name] => name == file || name == "library.json" || (described && DATABASES.contains(&ending(name).as_str())),
                _ => folder || matches!(ending(inside).as_str(), "kicad_sym" | "kicad_mod"),
            }
    })
}

fn chosen(dir: &Path, keep: &dyn Fn(&str, bool) -> bool) -> Result<Files, String> {
    if !dir.is_dir() {
        return Err(format!("The folder {} cannot be reached.", dir.display()));
    }
    let mut out = Files { name: file_name(dir), ..Files::default() };
    let (name, mut size) = (out.name.clone(), 0);
    walk(dir, &name, keep, 0, &mut size, &mut |name, path| out.add(name, path))?;
    Ok(out)
}

/// The files of a source; `copies` is where a repository is kept.
fn files(source: &Source, copies: &Path) -> Result<Files, Failure> {
    match source {
        Source::Folder { path } => Ok(in_folder(path)?),
        Source::Database { path } => Ok(with_database(path)?),
        Source::Git { url } => {
            let (from, into) = (git::checked_address(url)?, copies.join(copy_name(url)));
            git::follow(&from, &into)?;
            let name = url.trim_end_matches('/').rsplit(['/', ':']).next().unwrap_or_default().trim_end_matches(".git").to_string();
            Ok(in_folder(&into)?.named(name))
        }
        Source::Web { .. } => Err("A web service has no files.".to_string().into()),
    }
}

/// The files of the library as they are now; with `new` of the one that is being tried.
#[tauri::command]
pub async fn team_files(app: AppHandle, new: bool) -> Result<Files, Failure> {
    let (source, copies) = (source(&app, new)?, copies(&app)?);
    tauri::async_runtime::spawn_blocking(move || {
        let team = app.state::<Team>();
        // Two at once would work in the same copy of a repository.
        let _one = team.working.lock().unwrap_or_else(|e| e.into_inner());
        files(&source, &copies)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---- a web service ----------------------------------------------------------------------------------------------

/// Largest reply.
const LARGEST_REPLY: u64 = 32_000_000;

struct Service {
    vault: Box<dyn Vault>,
    /// The tokens that were looked up, by origin: a library can take thousands of requests.
    tokens: Mutex<BTreeMap<String, Option<String>>>,
    agent: ureq::Agent,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Reply {
    status: u16,
    body: String,
}

/// The address of something below `root`. The names in `path` come from the service.
fn below(root: &str, path: &str) -> Result<url::Url, String> {
    let bad = || "This address is not in the library.".to_string();
    let (root, _) = origin(&format!("{}/", root.trim_end_matches('/')))?;
    let plain = path.len() <= 1_000 && path.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.~%/".contains(&b));
    let up = path.split('/').any(|step| !step.is_empty() && step.to_ascii_lowercase().replace("%2e", ".").bytes().all(|b| b == b'.'));
    if !plain || up || path.starts_with('/') {
        return Err(bad());
    }
    let url = root.join(path).map_err(|_| bad())?;
    if url.origin() != root.origin() || !url.path().starts_with(root.path()) { Err(bad()) } else { Ok(url) }
}

impl Service {
    fn new(vault: Box<dyn Vault>) -> Service {
        Service { vault, tokens: Mutex::default(), agent: ureq::AgentBuilder::new().redirects(0).timeout(Duration::from_secs(60)).build() }
    }

    fn name(origin: &str) -> String {
        format!("library {origin}")
    }

    fn token(&self, origin: &str) -> Result<Option<String>, String> {
        let mut known = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(token) = known.get(origin) {
            return Ok(token.clone());
        }
        let token = self.vault.get(&Service::name(origin))?;
        known.insert(origin.into(), token.clone());
        Ok(token)
    }

    /// Keep the token for the service at an address, or delete it.
    fn set(&self, url: &str, token: Option<&str>) -> Result<(), String> {
        let (_, origin) = origin(url)?;
        let token = token.map(str::trim);
        if token.is_some_and(|t| t.is_empty() || !t.chars().all(|c| c.is_ascii_graphic())) {
            return Err("This is not a token: it is empty or has spaces or special characters in it.".into());
        }
        self.tokens.lock().unwrap_or_else(|e| e.into_inner()).remove(&origin);
        match token {
            Some(t) => self.vault.set(&Service::name(&origin), t),
            None => self.vault.delete(&Service::name(&origin)),
        }
    }

    fn get(&self, root: &str, path: &str) -> Result<Reply, Failure> {
        let url = below(root, path)?;
        let (at, token) = (url.origin().ascii_serialization(), self.token(&url.origin().ascii_serialization())?);
        let mut call = self.agent.get(url.as_str()).set("user-agent", "Electura").set("accept", "application/json");
        if let Some(t) = &token {
            call = call.set("authorization", &format!("Token {t}"));
        }
        let response = match call.call() {
            Ok(r) | Err(ureq::Error::Status(_, r)) => r,
            Err(ureq::Error::Transport(t)) => return Err(Failure::new("offline", format!("{at} cannot be reached: {}.", t.kind()))),
        };
        let status = response.status();
        if (300..400).contains(&status) {
            return Err(format!("{at} points to another address. Give that one, if you trust it.").into());
        }
        let mut bytes = Vec::new();
        if response.into_reader().take(LARGEST_REPLY + 1).read_to_end(&mut bytes).is_err() && status < 400 {
            return Err(Failure::new("offline", format!("The reply of {at} broke off.")));
        }
        if bytes.len() as u64 > LARGEST_REPLY {
            return Err(format!("A reply of {at} is too large to be read.").into());
        }
        let body = String::from_utf8_lossy(&bytes).into_owned();
        Ok(Reply { status, body: token.map_or(body.clone(), |t| body.replace(&t, "[your token]")) })
    }
}

/// The address of the web service that is in use or being tried.
fn service_at(app: &AppHandle, new: bool) -> Result<String, String> {
    match source(app, new)? {
        Source::Web { url } => Ok(url),
        _ => Err("This library is not in a web service.".into()),
    }
}

/// Send a request that `team.service` or `team.readReply` named.
#[tauri::command]
pub async fn team_request(app: AppHandle, new: bool, path: String) -> Result<Reply, Failure> {
    let root = service_at(&app, new)?;
    tauri::async_runtime::spawn_blocking(move || app.state::<Team>().service.get(&root, &path)).await.map_err(|e| e.to_string())?
}

/// Keep the token for the web service.
#[tauri::command]
pub async fn team_token(app: AppHandle, new: bool, token: String) -> Result<(), String> {
    let root = service_at(&app, new)?;
    blocking(move || app.state::<Team>().service.set(&root, Some(&token))).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::Arc;

    #[derive(Default, Clone)]
    struct Memory(Arc<Mutex<BTreeMap<String, String>>>);
    impl Vault for Memory {
        fn get(&self, name: &str) -> Result<Option<String>, String> {
            Ok(self.0.lock().unwrap().get(name).cloned())
        }
        fn set(&self, name: &str, secret: &str) -> Result<(), String> {
            self.0.lock().unwrap().insert(name.into(), secret.into());
            Ok(())
        }
        fn delete(&self, name: &str) -> Result<(), String> {
            self.0.lock().unwrap().remove(name);
            Ok(())
        }
    }

    /// A service on this computer that gives these replies one after the other, and what it was asked.
    fn answering(replies: &'static [&'static str]) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://127.0.0.1:{}/api/v1", listener.local_addr().unwrap().port());
        let seen = std::thread::spawn(move || {
            let answer = |reply: &str| {
                let (mut s, _) = listener.accept().unwrap();
                let head = BufReader::new(s.try_clone().unwrap()).lines().map_while(Result::ok).take_while(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
                let _ = s.write_all(reply.as_bytes());
                crate::net::hang_up(&s);
                head.to_lowercase()
            };
            replies.iter().map(|r| answer(r)).collect()
        });
        (at, seen)
    }

    #[test]
    fn the_token_goes_to_its_service_only_and_is_in_no_answer() {
        let memory = Memory::default();
        let s = Service::new(Box::new(memory.clone()));
        let (at, seen) = answering(&[
            "HTTP/1.1 401 Unauthorized\r\nconnection: close\r\n\r\n",
            "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\nyou said made-up-token",
            "HTTP/1.1 302 Found\r\nlocation: https://example.com/\r\nconnection: close\r\n\r\n",
            "HTTP/1.1 200 OK\r\ncontent-length: 99\r\nconnection: close\r\n\r\n{",
        ]);
        assert_eq!(s.get(&at, "").unwrap().status, 401);
        assert!(s.set(&at, Some("two words")).is_err() && s.set(&at, Some(" ")).is_err());
        s.set(&at, Some(" made-up-token\n")).unwrap();
        assert_eq!(memory.0.lock().unwrap().keys().cloned().collect::<Vec<_>>(), [format!("library {}", at.trim_end_matches("/api/v1"))]);
        assert_eq!(s.get(&at, "parts/a%20b.json").unwrap(), Reply { status: 200, body: "you said [your token]".into() });
        assert!(s.get(&at, "categories.json").unwrap_err().message.contains("another address"));
        assert_eq!(s.get(&at, "categories.json").unwrap_err().kind, "offline");
        let seen = seen.join().unwrap();
        assert!(seen[0].starts_with("get /api/v1/ ") && !seen[0].contains("authorization"), "{}", seen[0]);
        assert!(seen[1].starts_with("get /api/v1/parts/a%20b.json ") && seen[1].contains("authorization: token made-up-token"), "{}", seen[1]);
        let gone = s.get(&at, "").unwrap_err();
        assert!(gone.kind == "offline" && !gone.message.contains("made-up"), "{gone:?}");
        s.set(&at, None).unwrap();
        assert!(memory.0.lock().unwrap().is_empty());
    }

    #[test]
    fn a_token_goes_when_its_service_is_left() {
        let memory = Memory::default();
        let team = Team { next: Mutex::default(), working: Mutex::default(), service: Service::new(Box::new(memory.clone())) };
        let web = |url: &str| Source::Web { url: url.into() };
        team.service.set("https://a.example.com/v1", Some("made-up")).unwrap();
        team.leave(Some(web("https://a.example.com/v1")), Some(&web("https://a.example.com/other/v1"))).unwrap();
        assert_eq!(memory.0.lock().unwrap().len(), 1, "the other one at this address uses it too");
        team.leave(Some(web("https://a.example.com/v1")), Some(&Source::Folder { path: "x".into() })).unwrap();
        assert!(memory.0.lock().unwrap().is_empty());
    }

    #[test]
    fn a_name_from_the_service_leads_nowhere_else() {
        let root = "https://parts.example.com/api/v1";
        assert_eq!(below(root, "parts/category/1.json").unwrap().as_str(), "https://parts.example.com/api/v1/parts/category/1.json");
        for bad in ["../v2/", "parts/../../x", "parts/%2e%2E/x", "/other", "//example.com/", "https://example.com/", "a?b=1", "a#b", "a\\b", "a b", "parts/%2e./x"] {
            assert!(below(root, bad).is_err(), "{bad}");
        }
        assert!(below("http://parts.example.com/v1", "").is_err(), "a token is not sent where others can read it");
    }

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
        let see = |s: &PathBuf| files(&kept(s).unwrap(), &one.0).map(|f| f.texts.into_values().collect::<String>());
        assert_eq!(see(&settings[0]), see(&settings[1]));
        shared.file("parts.csv", "Number,Value\nEX-1,12k\n");
        for s in &settings {
            assert!(see(s).unwrap().contains("12k"));
        }
        std::fs::remove_dir_all(&shared.0).unwrap();
        assert!(see(&settings[0]).unwrap_err().message.contains("cannot be reached"));
    }

    #[test]
    fn the_copy_of_a_repository_that_is_not_used_any_more_goes() {
        let t = Temp::new("copies");
        let source = Source::Git { url: "https://example.com/a/parts".into() };
        t.file(&format!("{}/parts.csv", copy_name("https://example.com/a/parts")), "x");
        t.file("other/parts.csv", "x");
        tidy(&t.0, Some(&source));
        assert_eq!(std::fs::read_dir(&t.0).unwrap().count(), 1);
        let inside = in_folder(&t.0.join(copy_name("https://example.com/a/parts"))).unwrap().named("parts".into());
        assert_eq!((inside.name.as_str(), inside.texts.keys().map(String::as_str).collect::<Vec<_>>()), ("parts", vec!["parts/parts.csv"]));
        tidy(&t.0, None);
        assert_eq!(std::fs::read_dir(&t.0).unwrap().count(), 0);
    }

    #[test]
    fn a_database_comes_with_what_belongs_to_it() {
        let t = Temp::new("database");
        for name in ["parts.sqlite", "parts.sqlite-wal", "other.db", "x.kicad_dbl", "table.csv", "library.json", "symbols/Own.kicad_sym", "symbols/parts.db", "elsewhere/Own.kicad_sym"] {
            t.file(name, name);
        }
        let names = |file: &str| {
            let f = with_database(&t.0.join(file)).unwrap();
            let mut all: Vec<String> = f.texts.into_keys().chain(f.data.into_keys()).map(|p| p.split_once('/').unwrap().1.to_string()).collect();
            all.sort();
            all
        };
        assert_eq!(names("parts.sqlite"), ["library.json", "parts.sqlite", "parts.sqlite-wal", "symbols/Own.kicad_sym"]);
        assert_eq!(names("x.kicad_dbl"), ["library.json", "other.db", "parts.sqlite", "parts.sqlite-wal", "symbols/Own.kicad_sym", "x.kicad_dbl"]);
        // While a program writes it, half of it may be new.
        t.file("other.db-journal", WRITING);
        assert!(database(&t.0.join("other.db")).unwrap_err().contains("being written"));
        t.file("other.db-journal", [0; 8]);
        assert_eq!(database(&t.0.join("other.db")).unwrap(), (b"other.db".to_vec(), None));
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
