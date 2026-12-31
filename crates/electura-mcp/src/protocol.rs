//! The Model Context Protocol over standard input and output: one JSON-RPC message per line.
//!
//! Written from the specification, revision 2026-07-28. There is no handshake in it: every request says
//! in `_meta` which revision it speaks. Programs made for earlier revisions begin with `initialize`
//! instead, and are served as well.
//!
//! The main thread reads and answers what takes no time; the calls of tools are carried out one after
//! the other in a thread of their own. So a call can be stopped, and a ping answered, while one runs.
//! Whatever comes in, the server goes on: a line that makes no sense gets an error, and a fault in a
//! command ends that call only.

use crate::draft::ProjectFile;
use crate::tools::{self, Caller, Workbench};
use serde_json::{json, Value};
use std::cell::Cell;
use std::collections::HashMap;
use std::io::{self, BufRead, Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

/// The revision without a handshake.
const CURRENT: &str = "2026-07-28";
/// Those that begin with `initialize`, latest first. 2025-03-26 is missing because it asks for several
/// messages in one line, which no other revision has.
const EARLIER: &[&str] = &["2025-11-25", "2025-06-18", "2024-11-05"];

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";

/// How long a client may keep the list of tools, in milliseconds. It never changes while the server runs.
const KEEP_MS: u64 = 3_600_000;

/// Longest line that is read; KiCad files are passed in the arguments of a call.
const MOST_LINE: u64 = 64 << 20;

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const INTERNAL_ERROR: i64 = -32603;
const UNSUPPORTED_VERSION: i64 = -32022;

struct Failure {
    code: i64,
    message: String,
    data: Option<Value>,
}

fn failure(code: i64, message: impl Into<String>) -> Failure {
    Failure { code, message: message.into(), data: None }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Write a message. When nobody reads any more there is nothing to do about it here; the input ends then too.
fn send(message: &Value) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{message}").and_then(|()| out.flush());
}

fn answer(id: &Value, reply: Result<Value, Failure>) {
    send(&match reply {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(Failure { code, message, data }) => {
            let mut error = json!({ "code": code, "message": message });
            if let Some(data) = data {
                error["data"] = data;
            }
            json!({ "jsonrpc": "2.0", "id": id, "error": error })
        }
    });
}

/// The calls that have had no answer yet, by the text of their id, with the flag that stops them.
type Open = Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>;

/// A call of a tool on its way to the thread that carries it out.
struct Call {
    id: Value,
    name: String,
    args: Value,
    /// What the client wants to hear about progress under.
    token: Option<Value>,
    current: bool,
    cancelled: Arc<AtomicBool>,
}

/// Serve until the input ends.
pub fn serve(file: ProjectFile) {
    let closing = Arc::new(AtomicBool::new(false));
    let open = Open::default();
    let (calls, queue) = channel();
    let worker = {
        let (closing, open) = (closing.clone(), open.clone());
        thread::spawn(move || work(Workbench::of(file), &queue, &open, &closing))
    };
    let mut desk = Desk { calls, open, handshake: false };
    let mut input = io::stdin().lock();
    loop {
        match next_line(&mut input) {
            Line::End => break,
            Line::TooLong => answer(&Value::Null, Err(failure(INVALID_REQUEST, format!("A message may have at most {MOST_LINE} bytes")))),
            Line::Text(line) if line.trim_ascii().is_empty() => {}
            Line::Text(line) => desk.take(&line),
        }
    }
    // What was asked for before the end is still done, but long work is dropped.
    closing.store(true, Ordering::Relaxed);
    drop(desk);
    let _ = worker.join();
}

enum Line {
    Text(Vec<u8>),
    TooLong,
    End,
}

fn next_line(input: &mut impl BufRead) -> Line {
    let mut line = Vec::new();
    match input.take(MOST_LINE).read_until(b'\n', &mut line) {
        Ok(0) | Err(_) => Line::End,
        Ok(n) if n as u64 == MOST_LINE && !line.ends_with(b"\n") => match input.skip_until(b'\n') {
            Ok(_) => Line::TooLong,
            Err(_) => Line::End,
        },
        Ok(_) => Line::Text(line),
    }
}

/// Where messages arrive.
struct Desk {
    calls: Sender<Call>,
    open: Open,
    /// The client began with `initialize`: its requests carry no revision.
    handshake: bool,
}

impl Desk {
    fn take(&mut self, line: &[u8]) {
        let message: Value = match serde_json::from_slice(line) {
            Ok(m) => m,
            Err(e) => return answer(&Value::Null, Err(failure(PARSE_ERROR, format!("Parse error: {e}")))),
        };
        let id = message.get("id").filter(|id| id.is_string() || id.is_i64() || id.is_u64());
        let known = id.unwrap_or(&Value::Null);
        let invalid = |why: &str| answer(known, Err(failure(INVALID_REQUEST, format!("Invalid request: {why}"))));
        if !message.is_object() {
            return invalid("a line holds one JSON-RPC message, which is an object");
        }
        if message["jsonrpc"] != "2.0" {
            return invalid("\"jsonrpc\" must be \"2.0\"");
        }
        let Some(method) = message["method"].as_str() else {
            // This server asks nothing, so an answer belongs to nothing.
            if message.get("result").is_none() && message.get("error").is_none() {
                invalid("\"method\" is missing");
            }
            return;
        };
        let params = &message["params"];
        match (id, message.get("id")) {
            (None, None) => self.hear(method, params),
            (None, Some(_)) => invalid("\"id\" must be text or a whole number"),
            (Some(id), _) => {
                if let Some(reply) = self.request(id, method, params).transpose() {
                    answer(id, reply);
                }
            }
        }
    }

    /// A message that wants no answer.
    fn hear(&self, method: &str, params: &Value) {
        if method == "notifications/cancelled" {
            if let Some(flag) = lock(&self.open).get(&params["requestId"].to_string()) {
                flag.store(true, Ordering::Relaxed);
            }
        }
    }

    /// Answer a request, or hand it on and answer later: then `None`.
    fn request(&mut self, id: &Value, method: &str, params: &Value) -> Result<Option<Value>, Failure> {
        if !(params.is_object() || params.is_null()) {
            return Err(failure(INVALID_PARAMS, "Invalid params: \"params\" must be an object"));
        }
        let current = self.is_current(method, params)?;
        let done = |mut result: Value| {
            if current {
                result["resultType"] = json!("complete");
            }
            Ok(Some(result))
        };
        // What a client may keep, and for how long. The revisions before do not know of it.
        let kept = |mut result: Value| {
            if current {
                result["ttlMs"] = json!(KEEP_MS);
                result["cacheScope"] = json!("private");
            }
            done(result)
        };
        match method {
            "initialize" if !current => {
                self.handshake = true;
                let asked = params["protocolVersion"].as_str().unwrap_or("");
                let version = EARLIER.iter().find(|v| **v == asked).unwrap_or(&EARLIER[0]);
                done(json!({ "protocolVersion": version, "capabilities": { "tools": {} }, "serverInfo": server(), "instructions": tools::INSTRUCTIONS }))
            }
            "ping" if !current => done(json!({})),
            "server/discover" if current => {
                kept(json!({ "supportedVersions": [CURRENT], "capabilities": { "tools": {} }, "instructions": tools::INSTRUCTIONS, "_meta": { SERVER_KEY: server() } }))
            }
            "tools/list" => match params.get("cursor") {
                None | Some(Value::Null) => kept(json!({ "tools": tools::list() })),
                Some(_) => Err(failure(INVALID_PARAMS, "Invalid cursor: the list of tools comes in one piece")),
            },
            "tools/call" => self.call(id, params, current).map(|()| None),
            _ => Err(failure(METHOD_NOT_FOUND, format!("Method not found: {method}"))),
        }
    }

    /// Whether a request speaks the current revision, and not one that began with `initialize`.
    fn is_current(&self, method: &str, params: &Value) -> Result<bool, Failure> {
        let meta = &params["_meta"];
        match meta.get(VERSION_KEY) {
            Some(Value::String(v)) if v == CURRENT => match meta.get(CAPABILITIES_KEY) {
                Some(c) if c.is_object() => Ok(true),
                _ => Err(failure(INVALID_PARAMS, format!("Invalid params: _meta needs an object \"{CAPABILITIES_KEY}\""))),
            },
            Some(Value::String(v)) => {
                let data = json!({ "supported": [CURRENT], "requested": v });
                Err(Failure { code: UNSUPPORTED_VERSION, message: "Unsupported protocol version".into(), data: Some(data) })
            }
            Some(_) => Err(failure(INVALID_PARAMS, format!("Invalid params: \"{VERSION_KEY}\" must be text"))),
            None if self.handshake || method == "initialize" || method == "ping" => Ok(false),
            None => Err(failure(INVALID_PARAMS, format!("Invalid params: _meta needs \"{VERSION_KEY}\" ({CURRENT}); clients of earlier revisions begin with initialize"))),
        }
    }

    fn call(&self, id: &Value, params: &Value, current: bool) -> Result<(), Failure> {
        let name = params["name"].as_str().ok_or_else(|| failure(INVALID_PARAMS, "Invalid params: \"name\" of the tool is missing"))?;
        if !tools::exists(name) {
            return Err(failure(INVALID_PARAMS, format!("Unknown tool: {name}")));
        }
        let args = match params.get("arguments") {
            None | Some(Value::Null) => json!({}),
            Some(a) if a.is_object() => a.clone(),
            Some(_) => return Err(failure(INVALID_PARAMS, "Invalid params: \"arguments\" must be an object")),
        };
        let token = params["_meta"].get("progressToken").filter(|t| t.is_string() || t.is_number()).cloned();
        let cancelled = Arc::new(AtomicBool::new(false));
        {
            let mut open = lock(&self.open);
            if open.contains_key(&id.to_string()) {
                return Err(failure(INVALID_REQUEST, "Invalid request: a request with this id has had no answer yet"));
            }
            open.insert(id.to_string(), cancelled.clone());
        }
        let call = Call { id: id.clone(), name: name.into(), args, token, current, cancelled };
        self.calls.send(call).map_err(|_| failure(INTERNAL_ERROR, "The server is stopping"))
    }
}

fn server() -> Value {
    json!({ "name": "electura", "title": "Electura", "version": env!("CARGO_PKG_VERSION") })
}

/// Carry out the calls in the order they came.
fn work(mut bench: Workbench, queue: &Receiver<Call>, open: &Open, closing: &AtomicBool) {
    for call in queue {
        let mut dropped = false;
        let reply = if call.cancelled.load(Ordering::Relaxed) { Err("stopped".into()) } else { carry_out(&mut bench, &call, closing, &mut dropped) };
        lock(open).remove(&call.id.to_string());
        // Work was cut off because the client is gone. What it asked for after that builds on it.
        if dropped {
            return;
        }
        // A client that has withdrawn a call must not hear of it again.
        if call.cancelled.load(Ordering::Relaxed) {
            continue;
        }
        let (text, failed) = match reply {
            Ok(text) => (text, false),
            Err(text) => (text, true),
        };
        let mut result = json!({ "content": [{ "type": "text", "text": text }], "isError": failed });
        if call.current {
            result["resultType"] = json!("complete");
        }
        answer(&call.id, Ok(result));
    }
}

fn carry_out(bench: &mut Workbench, call: &Call, closing: &AtomicBool, dropped: &mut bool) -> Result<String, String> {
    let cancelled = || call.cancelled.load(Ordering::Relaxed);
    let mut told = -1.0;
    let mut progress = |at: f64, message: &str| {
        // It must grow from one message to the next.
        if let Some(token) = call.token.as_ref().filter(|_| at > told && !cancelled()) {
            told = at;
            send(&json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": { "progressToken": token, "progress": at, "total": 1, "message": message } }));
        }
    };
    let gave_up = Cell::new(false);
    let closing = || {
        gave_up.set(closing.load(Ordering::Relaxed));
        gave_up.get()
    };
    let mut caller = Caller { cancelled: &cancelled, closing: &closing, progress: &mut progress };
    // A draft is changed in one go at the end of a call, so a fault leaves it as it was.
    let reply = catch_unwind(AssertUnwindSafe(|| bench.run(&call.name, &call.args, &mut caller)));
    *dropped = gave_up.get();
    reply.unwrap_or_else(|_| Err("This call ran into a fault in Electura and was dropped. The draft is as it was before.".into()))
}

#[cfg(test)]
mod tests {
    use super::{next_line, Line, MOST_LINE};
    use std::io::{BufReader, Cursor, Read};

    #[test]
    fn a_line_that_is_too_long_is_skipped_as_a_whole() {
        let long = std::io::repeat(b'x').take(MOST_LINE + 10).chain(Cursor::new(b"\n{}\nlast".to_vec()));
        let mut input = BufReader::with_capacity(1 << 20, long);
        assert!(matches!(next_line(&mut input), Line::TooLong));
        assert!(matches!(next_line(&mut input), Line::Text(l) if l == b"{}\n"));
        assert!(matches!(next_line(&mut input), Line::Text(l) if l == b"last"));
        assert!(matches!(next_line(&mut input), Line::End));
    }
}
