//! Requests to part suppliers with the user's keys.
//!
//! What may be asked, where, and how each supplier wants its key is in `electura-parts`; the page gives
//! only the name of a source and a request to it. A key goes from the field where the user types it into
//! the key store of the system, and from there only to the address of its own source. The page can ask
//! whether there is a key, never what it is. No message from here has a key or an address with a key in
//! it.

use crate::keys::{blocking, System, Vault};
use crate::net;
use electura_parts::source::{source, Auth, Info, Request};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use url::Url;

const MAX_BODY: u64 = 16 * 1024 * 1024;

/// Headers a request may bring along. Those with a key in them are added here.
const HEADERS: &[&str] = &["accept", "content-type", "x-digikey-locale-site", "x-digikey-locale-language", "x-digikey-locale-currency"];

/// What the user got from a supplier. `id` is empty where one secret is all there is.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Key {
    #[serde(default)]
    id: String,
    secret: String,
}

pub struct Suppliers {
    vault: Box<dyn Vault>,
    /// Tokens made from a key, with the time they end. They are in memory only.
    tokens: Mutex<HashMap<&'static str, (String, Instant)>>,
}

impl Default for Suppliers {
    fn default() -> Self {
        Suppliers { vault: Box::new(System), tokens: Mutex::default() }
    }
}

#[derive(Serialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    status: u16,
    body: String,
    retry_after: Option<String>,
}

fn usable(id: &str) -> Result<&'static Info, String> {
    let info = source(id)?.info();
    match info.closed {
        Some(why) => Err(why.into()),
        None => Ok(info),
    }
}

/// The name of a key in the key store.
fn entry(info: &Info) -> String {
    format!("supplier:{}", info.id)
}

/// The address of a request, when it is one of this source.
fn address(info: &Info, url: &str) -> Result<Url, String> {
    let url = Url::parse(url).map_err(|_| "This is not a web address.".to_string())?;
    let own = url.origin().ascii_serialization() == info.access.origin && url.path().starts_with(info.access.path) && url.username().is_empty() && url.password().is_none();
    if own && net::allowed(&url) { Ok(url) } else { Err(format!("This request does not go to {}.", info.name)) }
}

impl Suppliers {
    fn set(&self, info: &'static Info, id: &str, secret: &str) -> Result<(), String> {
        let key = Key { id: id.trim().into(), secret: secret.trim().into() };
        let wanted = |name: &str| info.key.iter().any(|f| f.name == name);
        let good = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_graphic());
        if !wanted("secret") {
            return Err(format!("{} needs no key.", info.name));
        }
        if !good(&key.secret) || (wanted("id") && !good(&key.id)) {
            return Err("This is not a key: a field is empty or has spaces or special characters in it.".into());
        }
        self.forget_token(info);
        self.vault.set(&entry(info), &serde_json::to_string(&key).map_err(|_| "The key cannot be stored.".to_string())?)
    }

    fn key(&self, info: &Info) -> Result<Option<Key>, String> {
        let stored = self.vault.get(&entry(info))?;
        stored.map(|t| serde_json::from_str(&t).map_err(|_| format!("The stored key for {} cannot be read. Enter it again.", info.name))).transpose()
    }

    fn delete(&self, info: &'static Info) -> Result<(), String> {
        self.forget_token(info);
        self.vault.delete(&entry(info))
    }

    fn forget_token(&self, info: &Info) {
        if let Ok(mut t) = self.tokens.lock() {
            t.remove(info.id);
        }
    }

    /// The token in memory, or a new one. The inner error is the service's own refusal.
    fn token(&self, info: &'static Info, key: &Key, url: &str, scope: Option<&str>) -> Result<Result<(String, bool), Reply>, String> {
        if let Some((token, end)) = self.tokens.lock().ok().and_then(|t| t.get(info.id).cloned()) {
            if Instant::now() < end {
                return Ok(Ok((token, true)));
            }
        }
        let mut form = vec![("client_id", key.id.as_str()), ("client_secret", key.secret.as_str()), ("grant_type", "client_credentials")];
        form.extend(scope.map(|s| ("scope", s)));
        let reply = finish(info, key, agent().post(url).set("user-agent", "Electura").set("accept", "application/json").send_form(&form))?;
        if reply.status != 200 {
            // What is wrong with an id or secret comes as 400 or 401.
            let status = if (400..404).contains(&reply.status) { 401 } else { reply.status };
            return Ok(Err(Reply { status, body: String::new(), ..reply }));
        }
        #[derive(Deserialize)]
        struct Token {
            access_token: String,
            #[serde(default)]
            expires_in: u64,
        }
        let t: Token = serde_json::from_str(&reply.body).map_err(|_| format!("{} did not give access.", info.name))?;
        if let Ok(mut tokens) = self.tokens.lock() {
            tokens.insert(info.id, (t.access_token.clone(), Instant::now() + Duration::from_secs(t.expires_in.saturating_sub(30))));
        }
        Ok(Ok((t.access_token, false)))
    }

    /// Send a request to `url`, which [`address`] has checked.
    fn send(&self, info: &'static Info, auth: Auth, mut url: Url, request: &Request) -> Result<Reply, String> {
        if let Some((name, _)) = request.headers.iter().find(|(n, _)| !HEADERS.contains(&n.to_ascii_lowercase().as_str())) {
            return Err(format!("The header '{name}' is not allowed."));
        }
        let call = |url: &Url, more: &[(&str, &str)]| -> Result<ureq::Request, String> {
            let mut call = match request.method.as_str() {
                "GET" => agent().get(url.as_str()),
                "POST" => agent().post(url.as_str()),
                _ => return Err("This request is not allowed.".into()),
            };
            call = call.set("user-agent", "Electura").set("accept", "application/json");
            for (name, value) in request.headers.iter().map(|(n, v)| (n.as_str(), v.as_str())).chain(more.iter().copied()) {
                call = call.set(name, value);
            }
            Ok(call)
        };
        let go = |call: ureq::Request, key: &Key| {
            finish(info, key, match &request.body {
                Some(body) => call.send_string(body),
                None => call.call(),
            })
        };
        if matches!(auth, Auth::None) {
            return go(call(&url, &[])?, &Key { id: String::new(), secret: String::new() });
        }
        let key = self.key(info)?.ok_or_else(|| format!("There is no key for {} yet.", info.name))?;
        match auth {
            Auth::None => unreachable!("answered above"),
            Auth::Query { name } => {
                url.query_pairs_mut().append_pair(name, &key.secret);
                go(call(&url, &[])?, &key)
            }
            Auth::Token { url: at, scope, id_header } => loop {
                let (token, old) = match self.token(info, &key, at, scope)? {
                    Ok(t) => t,
                    Err(refused) => return Ok(refused),
                };
                let bearer = format!("Bearer {token}");
                let mut more = vec![("authorization", bearer.as_str())];
                more.extend(id_header.map(|h| (h, key.id.as_str())));
                let reply = go(call(&url, &more)?, &key)?;
                if reply.status == 401 {
                    self.forget_token(info);
                    if old {
                        continue; // it may have ended early: once more with a new one
                    }
                }
                return Ok(Reply { body: reply.body.replace(&token, "[token]"), ..reply });
            },
        }
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().redirects(0).timeout(Duration::from_secs(30)).build()
}

/// The reply without the key in it, should the service repeat it. An error says what kind it is and no
/// more, as its text could have the address in it.
fn finish(info: &Info, key: &Key, result: Result<ureq::Response, ureq::Error>) -> Result<Reply, String> {
    let response = match result {
        Ok(r) | Err(ureq::Error::Status(_, r)) => r,
        Err(ureq::Error::Transport(t)) => return Err(format!("{} cannot be reached: {}.", info.name, t.kind())),
    };
    let status = response.status();
    if (300..400).contains(&status) {
        return Err(format!("{} points to another address. Requests with your key are not sent on.", info.name));
    }
    let retry_after = response.header("retry-after").map(String::from);
    let mut bytes = Vec::new();
    let read = response.into_reader().take(MAX_BODY).read_to_end(&mut bytes);
    // Of a refusal the status says enough, also when its text breaks off.
    if read.is_err() && status < 400 {
        return Err(format!("The reply of {} broke off.", info.name));
    }
    let mut body = String::from_utf8_lossy(&bytes).into_owned();
    for secret in [&key.secret, &key.id] {
        if !secret.is_empty() {
            let encoded: String = url::form_urlencoded::byte_serialize(secret.as_bytes()).collect();
            body = body.replace(secret.as_str(), "[your key]").replace(&encoded, "[your key]");
        }
    }
    Ok(Reply { status, body, retry_after })
}

/// Keep the key for a supplier.
#[tauri::command]
pub async fn supplier_key_set(app: AppHandle, source: String, id: Option<String>, secret: String) -> Result<(), String> {
    let info = usable(&source)?;
    blocking(move || app.state::<Suppliers>().set(info, id.as_deref().unwrap_or_default(), &secret)).await
}

/// Is there a key for a supplier?
#[tauri::command]
pub async fn supplier_key_present(app: AppHandle, source: String) -> Result<bool, String> {
    let info = usable(&source)?;
    blocking(move || Ok(app.state::<Suppliers>().vault.get(&entry(info))?.is_some())).await
}

#[tauri::command]
pub async fn supplier_key_delete(app: AppHandle, source: String) -> Result<(), String> {
    let info = usable(&source)?;
    blocking(move || app.state::<Suppliers>().delete(info)).await
}

/// Send a request that `parts.search` or `parts.lookup` made.
#[tauri::command]
pub async fn supplier_request(app: AppHandle, source: String, request: Request) -> Result<Reply, String> {
    let info = usable(&source)?;
    let url = address(info, &request.url)?;
    blocking(move || app.state::<Suppliers>().send(info, info.access.auth, url, &request)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use electura_parts::source::{Place, SOURCES};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    /// Made up; not the keys of anything.
    const SECRET: &str = "made-up+secret/1";
    const ID: &str = "made-up-id";

    #[derive(Default)]
    struct Memory(Mutex<HashMap<String, String>>);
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

    fn suppliers() -> Suppliers {
        Suppliers { vault: Box::new(Memory::default()), tokens: Mutex::default() }
    }

    /// A service on this computer that gives these replies one after the other, and what it was asked.
    fn service(replies: &'static [&'static str]) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let seen = std::thread::spawn(move || {
            let answer = |reply: &str| {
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
                net::hang_up(&s);
                head + &String::from_utf8(body).unwrap()
            };
            replies.iter().map(|r| answer(r)).collect()
        });
        (at, seen)
    }

    fn info(id: &str) -> &'static Info {
        source(id).unwrap().info()
    }

    fn leak(text: String) -> &'static str {
        Box::leak(text.into_boxed_str())
    }

    #[test]
    fn every_open_source_is_on_the_list_of_hosts_and_a_closed_one_is_not() {
        for s in SOURCES {
            let (info, r) = (s.info(), s.search("10k", &Place::default()));
            assert_eq!(address(info, &r.url).is_ok(), info.closed.is_none(), "{}", info.id);
            assert_eq!(usable(info.id).is_ok(), info.closed.is_none());
            if let (Auth::Token { url, .. }, None) = (info.access.auth, info.closed) {
                assert!(net::allowed(&url.parse().unwrap()));
            }
            assert!(r.headers.iter().all(|(n, _)| HEADERS.contains(&n.as_str())), "{}", info.id);
        }
    }

    #[test]
    fn a_request_with_a_key_goes_only_to_its_own_source() {
        for bad in [
            "https://api.digikey.com/products/v4/search/keyword", "https://api.mouser.com.example.com/api/v1/search/keyword", "https://api.mouser.com@example.com/api/v1/search/",
            "http://api.mouser.com/api/v1/search/keyword", "https://api.mouser.com:8443/api/v1/search/keyword", "https://api.mouser.com/api/v1/search/../order/x", "https://api.mouser.com/api/v1/search/%2e%2e/cart", "words",
        ] {
            assert!(address(info("mouser"), bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_key_in_the_address_is_in_no_answer() {
        let (at, seen) = service(&["HTTP/1.1 403 Forbidden\r\nretry-after: 60\r\nconnection: close\r\n\r\nno: made-up+secret/1 and made-up%2Bsecret%2F1"]);
        let s = suppliers();
        s.set(info("mouser"), "", &format!(" {SECRET}\n")).unwrap();
        let r = Request { method: "POST".into(), url: String::new(), headers: vec![("content-type".into(), "application/json".into())], body: Some("{}".into()) };
        let reply = s.send(info("mouser"), info("mouser").access.auth, format!("{at}/x").parse().unwrap(), &r).unwrap();
        assert_eq!(reply, Reply { status: 403, body: "no: [your key] and [your key]".into(), retry_after: Some("60".into()) });
        assert!(seen.join().unwrap()[0].starts_with("POST /x?apiKey=made-up%2Bsecret%2F1 "));
        // Nobody listens there any more.
        let gone = s.send(info("mouser"), info("mouser").access.auth, format!("{at}/x").parse().unwrap(), &r).unwrap_err();
        assert!(gone.starts_with("Mouser cannot be reached") && !gone.contains("made-up") && !gone.contains("127.0.0.1"), "{gone}");
    }

    #[test]
    fn a_token_is_used_again_and_replaced_when_it_has_ended() {
        let (at, seen) = service(&[
            "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n{\"access_token\":\"t-1\",\"expires_in\":599,\"token_type\":\"Bearer\"}",
            "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\none t-1",
            "HTTP/1.1 401 Unauthorized\r\nconnection: close\r\n\r\n{}",
            "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n{\"access_token\":\"t-2\",\"expires_in\":599}",
            "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\ntwo",
        ]);
        let s = suppliers();
        let dk = info("digikey");
        assert!(s.set(dk, "", SECRET).is_err(), "it needs both");
        s.set(dk, ID, SECRET).unwrap();
        let auth = Auth::Token { url: leak(format!("{at}/token")), scope: None, id_header: Some("x-digikey-client-id") };
        let r = Request { method: "GET".into(), url: String::new(), headers: vec![], body: None };
        let ask = || s.send(dk, auth, format!("{at}/q").parse().unwrap(), &r).unwrap().body;
        assert_eq!(ask(), "one [token]");
        assert_eq!(ask(), "two");
        let seen = seen.join().unwrap();
        assert!(seen[0].starts_with("POST /token ") && seen[0].ends_with("client_id=made-up-id&client_secret=made-up%2Bsecret%2F1&grant_type=client_credentials"), "{}", seen[0]);
        assert!(seen[1].contains("authorization: Bearer t-1") && seen[1].contains("x-digikey-client-id: made-up-id") && !seen[1].contains("secret"), "{}", seen[1]);
        assert!(seen[2].contains("Bearer t-1") && seen[4].contains("Bearer t-2"));
    }

    #[test]
    fn a_refused_key_is_told_from_a_service_that_is_down() {
        let (at, seen) = service(&["HTTP/1.1 400 Bad Request\r\nconnection: close\r\n\r\ninvalid client made-up-id", "HTTP/1.1 503 Unavailable\r\nconnection: close\r\n\r\n"]);
        let s = suppliers();
        let dk = info("digikey");
        let auth = Auth::Token { url: leak(format!("{at}/token")), scope: None, id_header: None };
        let r = Request { method: "GET".into(), url: String::new(), headers: vec![], body: None };
        let ask = || s.send(dk, auth, format!("{at}/q").parse().unwrap(), &r);
        assert!(ask().unwrap_err().contains("no key"));
        s.set(dk, ID, SECRET).unwrap();
        assert_eq!(ask().unwrap(), Reply { status: 401, body: String::new(), retry_after: None });
        assert_eq!(ask().unwrap().status, 503);
        seen.join().unwrap();
        s.delete(dk).unwrap();
        assert!(ask().unwrap_err().contains("no key"));
    }

    #[test]
    fn a_reply_that_breaks_off_is_an_error_and_a_refusal_stays_one() {
        let (at, seen) = service(&["HTTP/1.1 200 OK\r\ncontent-length: 99\r\nconnection: close\r\n\r\n{\"half\":", "HTTP/1.1 503 Unavailable\r\ncontent-length: 99\r\nconnection: close\r\n\r\nback so"]);
        let s = suppliers();
        let r = Request { method: "GET".into(), url: String::new(), headers: vec![], body: None };
        let ask = || s.send(info("lcsc"), Auth::None, at.parse().unwrap(), &r);
        assert_eq!(ask().unwrap_err(), "The reply of LCSC broke off.");
        assert_eq!(ask().unwrap().status, 503);
        seen.join().unwrap();
    }

    #[test]
    fn no_other_headers_and_no_redirects() {
        let s = suppliers();
        let lcsc = info("lcsc");
        let r = Request { method: "GET".into(), url: String::new(), headers: vec![("Authorization".into(), "x".into())], body: None };
        assert!(s.send(lcsc, Auth::None, "http://127.0.0.1:9/".parse().unwrap(), &r).unwrap_err().contains("not allowed"));
        let (at, seen) = service(&["HTTP/1.1 302 Found\r\nlocation: https://example.com/\r\nconnection: close\r\n\r\n"]);
        assert!(s.send(lcsc, Auth::None, at.parse().unwrap(), &Request { headers: vec![], ..r }).unwrap_err().contains("another address"));
        seen.join().unwrap();
        assert!(s.set(lcsc, "", SECRET).is_err());
    }
}
