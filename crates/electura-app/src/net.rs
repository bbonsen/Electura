//! Requests to the few hosts the app may reach, for data a web page could not fetch itself.

use serde::Deserialize;

/// The hosts, shared with the development server (`scripts/dev-server.mjs`).
const HOSTS: &str = include_str!("../../../hosts.json");

/// Largest response accepted from a component-data host.
const MAX_RESPONSE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Deserialize)]
struct Host {
    host: String,
}

/// Is this a URL the app may fetch: https, on one of the hosts in `hosts.json`?
pub fn allowed(url: &url::Url) -> bool {
    let hosts: Vec<Host> = serde_json::from_str(HOSTS).unwrap_or_default();
    url.scheme() == "https" && url.port().is_none() && hosts.iter().any(|h| Some(h.host.as_str()) == url.host_str())
}

/// GET a URL on one of the allowed component-data hosts and return the body as text.
#[tauri::command]
pub async fn http_get(url: String) -> Result<String, String> {
    let parsed = url::Url::parse(&url).map_err(|e| format!("Bad URL: {e}"))?;
    if !allowed(&parsed) {
        return Err(format!("Requests to '{}' are not allowed.", parsed.host_str().unwrap_or("")));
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

/// End the connection of a server in a test in good order: say that nothing more comes and wait until
/// the other side has hung up. A socket that is only dropped can reach the reader as "connection
/// reset" on Windows, and with it the end of a reply that does not state its length.
#[cfg(test)]
pub fn hang_up(mut stream: &std::net::TcpStream) {
    use std::io::Read;
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    while stream.read(&mut [0; 256]).is_ok_and(|n| n > 0) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_listed_hosts_are_allowed() {
        let ok = |u: &str| allowed(&url::Url::parse(u).unwrap());
        let hosts: Vec<Host> = serde_json::from_str(HOSTS).expect("hosts.json is a list of {host, for}");
        assert!(!hosts.is_empty());
        for h in &hosts {
            assert!(ok(&format!("https://{}/api?q=1", h.host)), "{}", h.host);
            assert!(!ok(&format!("http://{}/", h.host)), "not without encryption");
            assert!(!ok(&format!("https://{}.example.com/", h.host)));
            assert!(!ok(&format!("https://{}:8443/", h.host)));
        }
        assert!(!ok("https://example.com/"));
        assert!(!ok(&format!("https://{}@example.com/", hosts[0].host)));
    }
}
