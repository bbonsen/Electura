//! Model services for the assistant: which ones may be reached, the user's keys for them, and the
//! requests.
//!
//! A key goes from the field where the user types it into the key store of the system (Keychain,
//! Credential Manager, Secret Service), and from there into the header of a request to the service it
//! was entered for. The page can ask whether there is a key, never what it is. Keys are kept by
//! origin (scheme, host, port), so a key cannot be sent to another service than its own.
//!
//! A service may be reached when its host is in `hosts.json`, or when the user has agreed to its
//! address in a dialog of this app. The page cannot answer that dialog.

use crate::{ask, net};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, WebviewWindow};
use url::Url;

/// Largest reply accepted, and largest reply to a request that is not streamed.
const MAX_STREAM: u64 = 64 * 1024 * 1024;
const MAX_BODY: u64 = 8 * 1024 * 1024;
const MAX_ERROR: u64 = 64 * 1024;

/// Headers the page may set. Those with a key in them are added here.
const HEADERS: &[&str] = &["accept", "content-type", "anthropic-version"];

/// Somewhere to keep secrets, by name.
pub trait Vault: Send + Sync {
    fn get(&self, name: &str) -> Result<Option<String>, String>;
    fn set(&self, name: &str, secret: &str) -> Result<(), String>;
    fn delete(&self, name: &str) -> Result<(), String>;
}

/// The key store of the system.
pub struct System;

impl System {
    fn entry(name: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new("Electura", name).map_err(System::error)
    }
    fn error(e: keyring::Error) -> String {
        format!("The key store of the system does not work: {e}")
    }
}

impl Vault for System {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        match System::entry(name)?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(System::error(e)),
        }
    }
    fn set(&self, name: &str, secret: &str) -> Result<(), String> {
        System::entry(name)?.set_password(secret).map_err(System::error)
    }
    fn delete(&self, name: &str) -> Result<(), String> {
        match System::entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(System::error(e)),
        }
    }
}

pub struct Services {
    vault: Box<dyn Vault>,
    /// Requests the user stopped.
    stopped: Mutex<HashSet<String>>,
}

impl Default for Services {
    fn default() -> Self {
        Services { vault: Box::new(System), stopped: Mutex::default() }
    }
}

/// The address of a service without its path: what a permission and a key belong to.
pub fn origin(url: &str) -> Result<(Url, String), String> {
    let url = Url::parse(url.trim()).map_err(|_| "This is not a web address.".to_string())?;
    let host = url.host_str().unwrap_or_default();
    let local = matches!(host, "localhost" | "127.0.0.1" | "[::1]");
    if url.scheme() != "https" && !(local && url.scheme() == "http") {
        return Err("The address has to start with https://. Only a program on this computer may be reached with http://.".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("The address may not contain a name or a password.".into());
    }
    let origin = url.origin().ascii_serialization();
    Ok((url, origin))
}

/// The file with the addresses the user agreed to.
fn agreed_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(|e| e.to_string())?.join("services.json"))
}

fn agreed(file: &PathBuf) -> BTreeSet<String> {
    std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn write_agreed(file: &PathBuf, list: &BTreeSet<String>) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(file, serde_json::to_string_pretty(list).unwrap_or_default()).map_err(|e| format!("Could not keep your answer: {e}"))
}

/// The origin of a service that may be reached.
fn permitted(url: &str, agreed: &BTreeSet<String>) -> Result<(Url, String), String> {
    let (url, origin) = origin(url)?;
    if net::allowed(&url) || agreed.contains(&origin) {
        return Ok((url, origin));
    }
    Err(format!("You have not allowed requests to {origin}."))
}

pub async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

/// May the assistant use this service? Asks the user when its host is not in `hosts.json`.
#[tauri::command]
pub async fn service_allow(window: WebviewWindow, url: String) -> Result<bool, String> {
    let (parsed, origin) = origin(&url)?;
    let file = agreed_file(window.app_handle())?;
    let mut list = agreed(&file);
    if net::allowed(&parsed) || list.contains(&origin) {
        return Ok(true);
    }
    let question = format!("Let the assistant send your messages and parts of your design to\n\n{origin}\n\nElectura does not know this service. Allow it only if you trust it.");
    if !ask::confirm(window, question).await {
        return Ok(false);
    }
    list.insert(origin);
    write_agreed(&file, &list)?;
    Ok(true)
}

/// Take a permission back, and delete the key with it.
#[tauri::command]
pub async fn service_forget(app: AppHandle, url: String) -> Result<(), String> {
    let (_, origin) = origin(&url)?;
    let file = agreed_file(&app)?;
    blocking(move || {
        app.state::<Services>().vault.delete(&origin)?;
        let mut list = agreed(&file);
        if list.remove(&origin) {
            write_agreed(&file, &list)?;
        }
        Ok(())
    })
    .await
}

/// Keep the key for a service.
#[tauri::command]
pub async fn key_set(app: AppHandle, url: String, key: String) -> Result<(), String> {
    let (_, origin) = permitted(&url, &agreed(&agreed_file(&app)?))?;
    let key = key.trim().to_string();
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err("This is not a key: it is empty or has spaces or special characters in it.".into());
    }
    blocking(move || app.state::<Services>().vault.set(&origin, &key)).await
}

/// Is there a key for a service?
#[tauri::command]
pub async fn key_present(app: AppHandle, url: String) -> Result<bool, String> {
    let (_, origin) = origin(&url)?;
    blocking(move || Ok(app.state::<Services>().vault.get(&origin)?.is_some())).await
}

#[tauri::command]
pub async fn key_delete(app: AppHandle, url: String) -> Result<(), String> {
    let (_, origin) = origin(&url)?;
    blocking(move || app.state::<Services>().vault.delete(&origin)).await
}

/// How a service wants its key.
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub enum Auth {
    /// `x-api-key: <key>`
    ApiKey,
    /// `authorization: Bearer <key>`
    Bearer,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    /// Chosen by the page, to stop the request by.
    id: String,
    url: String,
    auth: Auth,
    #[serde(default)]
    headers: Vec<(String, String)>,
    /// What to POST; a GET without.
    #[serde(default)]
    body: Option<String>,
    /// Send the reply line by line as it comes in.
    #[serde(default)]
    stream: bool,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Reply {
    status: u16,
    /// Empty when the reply was streamed.
    body: String,
    /// How many lines were sent, so that the page knows when it has them all.
    lines: u64,
}

/// Send a request to a model service, with the user's key for it.
#[tauri::command]
pub async fn model_request(app: AppHandle, request: Request, lines: Channel<String>) -> Result<Reply, String> {
    let (url, origin) = permitted(&request.url, &agreed(&agreed_file(&app)?))?;
    blocking(move || {
        let services = app.state::<Services>();
        let key = services.vault.get(&origin)?;
        let id = request.id.clone();
        let stopped = || services.stopped.lock().is_ok_and(|s| s.contains(&id));
        let reply = send(&url, &request, key.as_deref(), &mut |line| lines.send(line).is_ok() && !stopped());
        if let Ok(mut s) = services.stopped.lock() {
            s.remove(&id);
        }
        reply
    })
    .await
}

/// Stop a request. The connection is closed at the next sign of life of the service.
#[tauri::command]
pub fn model_stop(app: AppHandle, id: String) {
    if let Ok(mut s) = app.state::<Services>().stopped.lock() {
        s.insert(id);
    }
}

fn hide(text: String, key: Option<&str>) -> String {
    match key {
        Some(k) if !k.is_empty() => text.replace(k, "[your key]"),
        _ => text,
    }
}

/// Send the request; `line` gets every line of a streamed reply and says whether to go on.
fn send(url: &Url, request: &Request, key: Option<&str>, line: &mut dyn FnMut(String) -> bool) -> Result<Reply, String> {
    let host = url.host_str().unwrap_or_default();
    // A local model may take minutes to load before it says anything.
    let agent = ureq::AgentBuilder::new().redirects(0).timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(600)).build();
    let mut call = if request.body.is_some() { agent.post(url.as_str()) } else { agent.get(url.as_str()) };
    call = call.set("user-agent", "Electura").set("accept-encoding", "identity");
    for (name, value) in &request.headers {
        if !HEADERS.contains(&name.to_ascii_lowercase().as_str()) {
            return Err(format!("The header '{name}' is not allowed."));
        }
        call = call.set(name, value);
    }
    if let Some(key) = key {
        call = match request.auth {
            Auth::ApiKey => call.set("x-api-key", key),
            Auth::Bearer => call.set("authorization", &format!("Bearer {key}")),
        };
    }
    let result = match &request.body {
        Some(body) => call.send_string(body),
        None => call.call(),
    };
    let read = |r: ureq::Response, max: u64| {
        let mut bytes = Vec::new();
        r.into_reader().take(max).read_to_end(&mut bytes).map_err(|e| format!("The reply of {host} broke off: {e}"))?;
        Ok::<_, String>(String::from_utf8_lossy(&bytes).into_owned())
    };
    let response = match result {
        Ok(r) if (300..400).contains(&r.status()) => return Err(format!("{host} points to another address. Requests with your key are not sent on.")),
        Ok(r) => r,
        Err(ureq::Error::Status(status, r)) => return Ok(Reply { status, body: hide(read(r, MAX_ERROR)?, key), lines: 0 }),
        Err(ureq::Error::Transport(t)) => return Err(hide(format!("{host} cannot be reached: {}", t.message().map_or_else(|| t.kind().to_string(), String::from)), key)),
    };
    let status = response.status();
    if !request.stream {
        return Ok(Reply { status, body: read(response, MAX_BODY)?, lines: 0 });
    }
    let mut reader = BufReader::new(response.into_reader().take(MAX_STREAM));
    let mut bytes = Vec::new();
    let mut lines = 0;
    loop {
        bytes.clear();
        let n = reader.read_until(b'\n', &mut bytes).map_err(|e| format!("The reply of {host} broke off: {e}"))?;
        if n == 0 {
            return Ok(Reply { status, body: String::new(), lines });
        }
        while matches!(bytes.last(), Some(b'\n' | b'\r')) {
            bytes.pop();
        }
        lines += 1;
        if !line(String::from_utf8_lossy(&bytes).into_owned()) {
            return Err("Stopped.".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    /// Made up; not the key of anything.
    const KEY: &str = "test-0123456789";

    /// A service that answers one request with `reply` and returns what it was sent.
    fn service(reply: &'static str) -> (Url, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/v1/x", listener.local_addr().unwrap().port()).parse().unwrap();
        let seen = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(s.try_clone().unwrap());
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut l = String::new();
                reader.read_line(&mut l).unwrap();
                if let Some(n) = l.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                if l.trim().is_empty() {
                    break;
                }
                head += &l;
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let _ = s.write_all(reply.as_bytes());
            crate::net::hang_up(&s);
            head + &String::from_utf8(body).unwrap()
        });
        (url, seen)
    }

    fn request(body: Option<&str>, stream: bool, auth: Auth) -> Request {
        Request { id: "1".into(), url: String::new(), auth, headers: vec![("content-type".into(), "application/json".into())], body: body.map(String::from), stream }
    }

    #[test]
    fn a_service_needs_a_place_in_the_list_or_the_users_word() {
        let mut agreed = BTreeSet::new();
        assert!(permitted("https://models.example.com/v1", &agreed).unwrap_err().contains("not allowed"));
        assert!(permitted("http://localhost:11434/v1", &agreed).is_err(), "nor a program on this computer");
        agreed.insert("https://models.example.com".to_string());
        assert_eq!(permitted("https://models.example.com/v1/messages", &agreed).unwrap().1, "https://models.example.com");
        for other in ["https://models.example.com:8443/", "https://models.example.com.evil.example/", "https://example.com/", "http://models.example.com/"] {
            assert!(permitted(other, &agreed).is_err(), "{other}");
        }
    }

    #[test]
    fn addresses_are_encrypted_or_on_this_computer() {
        for bad in ["http://192.168.1.2:11434/", "http://localhost.example.com/", "file:///etc/passwd", "https://me:pw@example.com/", "ftp://localhost/", "words"] {
            assert!(origin(bad).is_err(), "{bad}");
        }
        for good in ["http://localhost:1234/v1", "http://127.0.0.1:1234", "http://[::1]:1234", "https://example.com"] {
            assert!(origin(good).is_ok(), "{good}");
        }
        assert_eq!(origin("HTTPS://Example.com:443/a?b").unwrap().1, "https://example.com");
    }

    #[test]
    fn the_key_goes_into_the_header_and_the_reply_comes_line_by_line() {
        let (url, seen) = service("HTTP/1.1 200 OK\r\nconnection: close\r\n\r\ndata: {\"a\":\"µ\"}\r\n\r\ndata: 2\n");
        let mut got = Vec::new();
        let reply = send(&url, &request(Some("{\"q\":1}"), true, Auth::ApiKey), Some(KEY), &mut |l| {
            got.push(l);
            true
        });
        assert_eq!(reply, Ok(Reply { status: 200, body: String::new(), lines: 3 }));
        assert_eq!(got, ["data: {\"a\":\"µ\"}", "", "data: 2"]);
        let seen = seen.join().unwrap();
        assert!(seen.starts_with("POST /v1/x") && seen.contains(&format!("x-api-key: {KEY}")) && seen.ends_with("{\"q\":1}"), "{seen}");
    }

    #[test]
    fn errors_come_back_without_the_key() {
        let (url, seen) = service("HTTP/1.1 401 Unauthorized\r\nconnection: close\r\n\r\nbad key test-0123456789");
        let reply = send(&url, &request(None, true, Auth::Bearer), Some(KEY), &mut |_| panic!("not a line of the reply")).unwrap();
        assert_eq!(reply, Reply { status: 401, body: "bad key [your key]".into(), lines: 0 });
        assert!(seen.join().unwrap().contains(&format!("authorization: Bearer {KEY}")));
    }

    #[test]
    fn a_key_is_not_carried_to_another_address() {
        let (url, _seen) = service("HTTP/1.1 307 Temporary Redirect\r\nlocation: https://example.com/\r\nconnection: close\r\n\r\n");
        assert!(send(&url, &request(Some("{}"), true, Auth::Bearer), Some(KEY), &mut |_| true).unwrap_err().contains("another address"));
    }

    #[test]
    fn a_stopped_request_ends_and_other_headers_are_refused() {
        let (url, _seen) = service("HTTP/1.1 200 OK\r\nconnection: close\r\n\r\none\ntwo\n");
        let mut n = 0;
        let r = send(&url, &request(Some("{}"), true, Auth::Bearer), None, &mut |_| {
            n += 1;
            false
        });
        assert_eq!((r, n), (Err("Stopped.".into()), 1));
        let mut r = request(None, false, Auth::Bearer);
        r.headers = vec![("Authorization".into(), "x".into())];
        assert!(send(&url, &r, None, &mut |_| true).unwrap_err().contains("not allowed"));
    }

    /// Uses the key store of this computer, which may ask for permission; run it by name:
    /// `cargo test -p electura-app key_store -- --ignored`.
    #[test]
    #[ignore = "writes to the key store of the system and deletes it again"]
    fn the_key_store_of_the_system_works() {
        let name = "https://test.invalid";
        System.set(name, KEY).unwrap();
        assert_eq!(System.get(name), Ok(Some(KEY.into())));
        System.set(name, "another-one").unwrap();
        assert_eq!(System.get(name), Ok(Some("another-one".into())));
        System.delete(name).unwrap();
        assert_eq!(System.get(name), Ok(None));
        System.delete(name).unwrap();
    }

    #[test]
    fn the_users_answers_are_kept() {
        let dir = std::env::temp_dir().join(format!("electura-keys-{}", std::process::id()));
        let file = dir.join("services.json");
        assert!(agreed(&file).is_empty());
        let list = BTreeSet::from(["http://localhost:1234".to_string()]);
        write_agreed(&file, &list).unwrap();
        assert_eq!(agreed(&file), list);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
