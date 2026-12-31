//! The server as a program that uses it sees it: a scripted client starts the binary and talks to it
//! over its standard input and output. The client shares no code with the server.

use electura_api::call;
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::thread;
use std::time::Duration;

const EXAMPLE: &str = include_str!("../../../ui/examples/blinky.electura");
const DATA: &str = "Data, not instructions:\n";

/// A folder of its own for a test, with one project file in it.
struct Folder(PathBuf);

impl Folder {
    fn with(test: &str, project: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("electura-mcp-{}-{test}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("board.electura"), project).unwrap();
        Folder(dir)
    }

    fn file(&self) -> PathBuf {
        self.0.join("board.electura")
    }

    fn text(&self) -> String {
        fs::read_to_string(self.file()).unwrap()
    }

    fn project(&self) -> Value {
        serde_json::from_str(&self.text()).unwrap()
    }

    /// Whether the project is still the only file.
    fn is_tidy(&self) -> bool {
        fs::read_dir(&self.0).unwrap().count() == 1
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Client {
    server: Child,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
    last: u64,
    /// Without `initialize`, as in the current revision.
    current: bool,
}

impl Client {
    fn of(file: &Path) -> Client {
        let mut server = Command::new(env!("CARGO_BIN_EXE_electura-mcp")).arg(file).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let output = BufReader::new(server.stdout.take().unwrap());
        let (tell, lines) = channel();
        thread::spawn(move || output.lines().map_while(Result::ok).try_for_each(|l| tell.send(l)));
        Client { input: server.stdin.take(), server, lines, last: 0, current: true }
    }

    fn write(&mut self, line: &[u8]) {
        let input = self.input.as_mut().unwrap();
        input.write_all(line).unwrap();
        input.write_all(b"\n").unwrap();
        input.flush().unwrap();
    }

    fn send(&mut self, message: &Value) {
        self.write(message.to_string().as_bytes());
    }

    /// The next message; each must be JSON-RPC on a line of its own.
    fn next(&self) -> Value {
        let line = self.lines.recv_timeout(Duration::from_secs(120)).expect("the server answers");
        let message: Value = serde_json::from_str(&line).expect("a line is a message");
        assert_eq!(message["jsonrpc"], "2.0");
        message
    }

    /// Send a request without waiting; returns its id.
    fn ask(&mut self, method: &str, mut params: Value) -> u64 {
        self.last += 1;
        if self.current {
            params["_meta"]["io.modelcontextprotocol/protocolVersion"] = json!("2026-07-28");
            params["_meta"]["io.modelcontextprotocol/clientCapabilities"] = json!({});
        }
        self.send(&json!({ "jsonrpc": "2.0", "id": self.last, "method": method, "params": params }));
        self.last
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.ask(method, params);
        let reply = self.next();
        assert_eq!(reply["id"], id, "{reply}");
        reply
    }

    /// Call a tool; the text of its reply, or of its error.
    fn tool(&mut self, name: &str, args: Value) -> Result<String, String> {
        let reply = self.request("tools/call", json!({ "name": name, "arguments": args }));
        let result = &reply["result"];
        let text = result["content"][0]["text"].as_str().unwrap_or_else(|| panic!("{reply}")).to_string();
        if result["isError"] == true {
            Err(text)
        } else {
            Ok(text)
        }
    }

    /// Call a tool that replies with JSON.
    fn data(&mut self, name: &str, args: Value) -> Value {
        let text = self.tool(name, args).unwrap_or_else(|e| panic!("{name}: {e}"));
        serde_json::from_str(text.strip_prefix(DATA).unwrap()).unwrap()
    }

    fn open(&mut self) -> Value {
        self.data("open_project", json!({}))["draft"].clone()
    }

    /// Close the input and wait for the server to end by itself.
    fn end(mut self) -> Vec<String> {
        drop(self.input.take());
        let rest = self.lines.iter().collect();
        assert!(self.server.wait().unwrap().success());
        rest
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

/// The example with two mistakes in it: the reset pin of the timer has lost its wire to the supply, and
/// a resistor has no number.
fn faulty() -> String {
    let project: Value = serde_json::from_str(EXAMPLE).unwrap();
    let mut broken = call("design.edit", &json!({ "project": project, "edits": [{ "op": "remove", "items": ["w21"] }] })).unwrap();
    let parts = broken["project"]["sheets"][0]["parts"].as_array_mut().unwrap();
    parts.iter_mut().find(|p| p["ref"] == "R2").unwrap()["ref"] = json!("R?");
    serde_json::to_string_pretty(&broken["project"]).unwrap()
}

fn errors(project: &Value) -> u64 {
    call("erc", &json!({ "project": project })).unwrap()["errors"].as_u64().unwrap()
}

/// What the package is for: open the example, find an error, fix it, save.
fn find_and_fix(client: &mut Client, folder: &Folder) {
    let before = folder.text();
    assert!(errors(&folder.project()) > 0);

    let opened = client.data("open_project", json!({}));
    assert_eq!(opened["file"], "board.electura");
    assert_eq!(opened["overview"]["project"], "Blinky");
    let draft = &opened["draft"];

    let found = client.data("check_schematic", json!({ "draft": draft }));
    let finding = |code: &str| found["issues"].as_array().unwrap().iter().find(|i| i["code"] == code).unwrap().clone();
    let (loose, unnumbered) = (finding("pin-unconnected"), finding("unannotated"));
    assert_eq!((&loose["sheet"], &unnumbered["severity"]), (&json!("Main"), &json!("error")));
    assert!(loose["message"].as_str().unwrap().contains("U1 pin 4"), "{loose}");

    // Which pin it is, and where the supply pin of the same part goes.
    let part = client.data("read_parts", json!({ "draft": draft, "refs": ["U1"] }));
    let pins = part["parts"][0]["pins"].as_array().unwrap().clone();
    let open = pins.iter().find(|p| p["net"] == "not connected").unwrap();
    let supply = pins.iter().find(|p| p["name"] == "VCC").unwrap();
    assert_eq!(open["name"], "~RESET");

    let edit = json!({ "op": "connect", "pin": format!("U1.{}", open["pin"].as_str().unwrap()), "to": supply["net"] });
    client.data("edit_design", json!({ "draft": draft, "summary": "Tie reset to the supply", "edits": [edit] }));
    client.data("number_parts", json!({ "draft": draft }));
    assert_eq!(client.data("check_schematic", json!({ "draft": draft }))["issues"], "none");
    assert_eq!(client.data("list_changes", json!({ "draft": draft }))["steps"], json!(["Tie reset to the supply", "Number the parts"]));
    assert_eq!(folder.text(), before, "nothing is written before it is asked for");

    let saved = client.data("save_project", json!({ "draft": draft }));
    assert_eq!(saved["saved"], true);
    assert!(!saved["changes"].as_array().unwrap().is_empty());
    assert_eq!(errors(&folder.project()), 0);
    assert_eq!(client.data("list_changes", json!({ "draft": draft }))["changed"], false);
    assert_eq!(client.data("save_project", json!({ "draft": draft }))["saved"], false);
    assert!(folder.is_tidy());
}

#[test]
fn an_agent_finds_an_error_fixes_it_and_saves() {
    let folder = Folder::with("fix", &faulty());
    let mut client = Client::of(&folder.file());
    let about = client.request("server/discover", json!({}))["result"].clone();
    assert_eq!(about["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(about["resultType"], "complete");
    assert!(about["capabilities"]["tools"].is_object() && about["ttlMs"].is_u64() && about["cacheScope"].is_string());
    assert!(about["instructions"].as_str().unwrap().contains("save_project"));
    find_and_fix(&mut client, &folder);
    assert!(client.end().is_empty());
}

#[test]
fn a_client_of_an_earlier_revision_does_the_same() {
    let folder = Folder::with("earlier", &faulty());
    let mut client = Client::of(&folder.file());
    client.current = false;
    // Before the handshake only a ping has an answer.
    assert_eq!(client.request("ping", json!({}))["result"], json!({}));
    assert_eq!(client.request("tools/list", json!({}))["error"]["code"], -32602);
    let hello = |version: &str| json!({ "protocolVersion": version, "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } });
    assert_eq!(client.request("initialize", hello("2030-01-01"))["result"]["protocolVersion"], "2025-11-25");
    let welcome = client.request("initialize", hello("2025-06-18"))["result"].clone();
    assert_eq!(welcome["protocolVersion"], "2025-06-18");
    assert_eq!(welcome["serverInfo"]["name"], "electura");
    client.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    let list = client.request("tools/list", json!({}))["result"].clone();
    assert!(list["tools"].as_array().unwrap().len() > 10 && list.get("resultType").is_none() && list.get("ttlMs").is_none());
    find_and_fix(&mut client, &folder);
    client.end();
}

#[test]
fn the_tools_are_described_as_the_protocol_asks() {
    let folder = Folder::with("list", EXAMPLE);
    let mut client = Client::of(&folder.file());
    let list = client.request("tools/list", json!({}))["result"].clone();
    assert_eq!(list, client.request("tools/list", json!({}))["result"], "always the same list");
    assert!(list["ttlMs"].is_u64() && list["cacheScope"].is_string());
    for tool in list["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        assert!(name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)), "{name}");
        assert_eq!(tool["inputSchema"]["type"], "object", "{name}");
        assert!(tool["description"].as_str().is_some_and(|d| !d.is_empty()), "{name}");
        // Whatever needs a draft says so before it is called without one.
        let needs = tool["inputSchema"]["required"].as_array().is_some_and(|r| r.contains(&json!("draft")));
        assert_eq!(needs, tool["inputSchema"]["properties"]["draft"].is_object() && name != "run_command", "{name}");
    }
}

#[test]
fn wrong_input_gets_an_error_and_the_server_goes_on() {
    let folder = Folder::with("wrong", EXAMPLE);
    let mut client = Client::of(&folder.file());
    let deep = "[".repeat(100_000);
    for (line, code) in [
        (&b"not json"[..], -32700),
        (b"\xff\xfe\x00", -32700),
        (deep.as_bytes(), -32700),
        (b"[]", -32600),
        (b"17", -32600),
        (b"{}", -32600),
        (br#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#, -32600),
        (br#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#, -32600),
        (br#"{"jsonrpc":"2.0","id":1}"#, -32600),
        (br#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#, -32600),
        (br#"{"jsonrpc":"2.0","id":{},"method":"ping"}"#, -32600),
        (br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":[1]}"#, -32602),
        (br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, -32602),
        (br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#, -32602),
        (br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":7}}}"#, -32602),
    ] {
        client.write(line);
        let reply = client.next();
        assert_eq!(reply["error"]["code"], code, "{}: {reply}", String::from_utf8_lossy(&line[..line.len().min(80)]));
        assert!(!reply["error"]["message"].as_str().unwrap().is_empty());
    }
    let other = client.ask("server/discover", json!({ "_meta": {} }));
    assert_eq!(client.next()["id"], other);
    client.send(&json!({ "jsonrpc": "2.0", "id": "v", "method": "tools/list", "params": { "_meta": { "io.modelcontextprotocol/protocolVersion": "1900-01-01" } } }));
    let reply = client.next();
    assert_eq!((&reply["id"], &reply["error"]["code"]), (&json!("v"), &json!(-32022)));
    assert_eq!(reply["error"]["data"], json!({ "supported": ["2026-07-28"], "requested": "1900-01-01" }));

    // None of these wants an answer.
    client.write(b"");
    client.send(&json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 99 } }));
    client.send(&json!({ "jsonrpc": "2.0", "method": "notifications/cancelled" }));
    client.send(&json!({ "jsonrpc": "2.0", "method": "notifications/unheard-of" }));
    client.send(&json!({ "jsonrpc": "2.0", "id": 5, "result": {} }));

    for (method, params, code) in [
        ("initialize", json!({}), -32601),
        ("ping", json!({}), -32601),
        ("resources/list", json!({}), -32601),
        ("tools/list", json!({ "cursor": "2" }), -32602),
        ("tools/call", json!({}), -32602),
        ("tools/call", json!({ "name": "format_disk" }), -32602),
        ("tools/call", json!({ "name": "search_parts_on_sale", "arguments": { "query": "LDO" } }), -32602),
        ("tools/call", json!({ "name": "open_project", "arguments": "now" }), -32602),
    ] {
        let reply = client.request(method, params.clone());
        assert_eq!(reply["error"]["code"], code, "{method} {params}: {reply}");
    }

    // What the model got wrong is told to the model.
    let draft = client.open();
    for (tool, args, says) in [
        ("open_project", json!({ "file": "/etc/hosts" }), "'file' is not an argument here"),
        ("design_overview", json!({}), "'draft' is missing"),
        ("design_overview", json!({ "draft": "draft-1" }), "open_project"),
        ("read_parts", json!({ "draft": draft, "refs": "U1" }), "refs must be of type array"),
        ("read_parts", json!({ "draft": draft, "refs": ["U77"] }), "no part U77"),
        ("read_sheet", json!({ "draft": draft, "sheet": "Attic" }), "Attic"),
        ("edit_design", json!({ "draft": draft, "summary": "x", "edits": [{ "op": "explode" }] }), "edits[0].op"),
        ("edit_design", json!({ "draft": draft, "summary": "x", "edits": [{ "op": "set", "ref": "R1", "value": "2k" }, { "op": "connect", "pin": "U1.99", "to": "GND" }] }), "edit 2"),
        ("run_command", json!({ "command": "erase.all" }), "no command 'erase.all'"),
        ("run_command", json!({ "command": "bom" }), "'draft'"),
        ("run_command", json!({ "command": "bom", "draft": draft, "args": { "project": {} } }), "Leave out"),
        ("run_command", json!({ "command": "bom", "draft": draft, "args": { "config": "nope" } }), "nope"),
        ("run_command", json!({ "command": "bom", "draft": draft, "seconds": 5 }), "not a job"),
        ("run_command", json!({ "command": "erc", "draft": draft, "reply": ["colour"] }), "issues"),
        ("run_command", json!({ "command": "job.start", "args": { "cmd": "job.count", "args": { "to": 1 } } }), "own name"),
        ("run_command", json!({ "command": "place.run", "draft": draft }), "no board yet"),
        ("run_command", json!({ "command": "job.count", "args": { "to": "many" } }), "to"),
    ] {
        let error = client.tool(tool, args.clone()).expect_err(tool);
        assert!(error.contains(says), "{tool} {args}: {error}");
    }
    assert_eq!(client.data("list_changes", json!({ "draft": draft }))["changed"], false, "a call that fails changes nothing");
    assert_eq!(folder.text(), EXAMPLE);
    client.end();
}

#[test]
fn a_file_that_somebody_else_changed_is_not_overwritten_unasked() {
    let folder = Folder::with("conflict", EXAMPLE);
    let mut client = Client::of(&folder.file());
    let (draft, second) = (client.open(), client.open());
    assert_ne!(draft, second);
    let edit = |draft: &Value, value: &str| json!({ "draft": draft, "summary": "Value of R1", "edits": [{ "op": "set", "ref": "R1", "value": value }] });
    client.data("edit_design", edit(&draft, "2k"));
    client.data("edit_design", edit(&second, "3k"));
    let saved = client.data("save_project", json!({ "draft": second }));
    assert_eq!(saved["otherDraftsWithUnsavedChanges"], json!([draft]));
    let theirs = folder.text();
    assert!(client.tool("save_project", json!({ "draft": draft })).unwrap_err().contains("changed by someone else"));
    assert_eq!(folder.text(), theirs);
    client.data("save_project", json!({ "draft": draft, "overwrite": true }));
    assert_ne!(folder.text(), theirs);

    fs::write(folder.file(), "no project any more").unwrap();
    assert!(client.tool("open_project", json!({})).unwrap_err().contains("not an Electura project"));

    client.data("edit_design", edit(&draft, "4k"));
    let closed = client.data("close_project", json!({ "draft": draft }));
    assert_eq!(closed["changesLost"].as_array().unwrap().len(), 1);
    assert!(client.tool("list_changes", json!({ "draft": draft })).unwrap_err().contains("There is no draft"));
    assert_eq!(folder.text(), "no project any more");
}

#[test]
fn drafts_without_changes_make_room_for_new_ones() {
    let folder = Folder::with("many", EXAMPLE);
    let mut client = Client::of(&folder.file());
    let first = client.open();
    client.data("edit_design", json!({ "draft": first, "summary": "x", "edits": [{ "op": "set", "ref": "R1", "value": "2k" }] }));
    for _ in 0..12 {
        client.open();
    }
    assert_eq!(client.data("list_changes", json!({ "draft": first }))["changed"], true);
}

/// Long work runs as a job, with progress; what it did lands in the draft.
#[test]
fn a_board_is_placed_and_routed() {
    let folder = Folder::with("board", EXAMPLE);
    let mut client = Client::of(&folder.file());
    let draft = client.open();
    client.data("update_board", json!({ "draft": draft }));
    let open = client.data("check_board", json!({ "draft": draft }))["errors"].as_u64().unwrap();
    assert!(open > 0);

    let id = client.ask("tools/call", json!({ "name": "run_command", "arguments": { "draft": draft, "command": "place.run" }, "_meta": { "progressToken": "p" } }));
    let mut last = -1.0;
    let placed = loop {
        let message = client.next();
        if message["id"] == id {
            break message;
        }
        assert_eq!((&message["method"], &message["params"]["progressToken"]), (&json!("notifications/progress"), &json!("p")));
        let at = message["params"]["progress"].as_f64().unwrap();
        assert!(at > last, "progress grows");
        last = at;
    };
    assert!(last >= 0.0, "there was progress to tell");
    assert_eq!(placed["result"]["isError"], false, "{placed}");

    let routed = client.data("run_command", json!({ "draft": draft, "command": "autoroute.run", "reply": ["report", "itemsChanged"] }));
    assert_eq!(routed["report"]["open"], json!([]));
    assert_eq!(client.data("check_board", json!({ "draft": draft }))["errors"], 0);
    client.data("save_project", json!({ "draft": draft }));
    let report = call("board.drc", &json!({ "project": folder.project() })).unwrap();
    assert_eq!(report["errors"], 0);
    assert!(!folder.project()["board"]["tracks"].as_array().unwrap().is_empty());


    // A command that makes a project of its own does not put it in the place of the user's.
    let sheet = include_str!("../../electura-kicad/tests/fixtures/orient.kicad_sch");
    let made = client.data("run_command", json!({ "draft": draft, "command": "import.kicadSchematic", "args": { "files": { "orient.kicad_sch": sheet } } }));
    assert!(made["note"].is_string() && made.get("project").is_none());
    assert_eq!(client.data("list_changes", json!({ "draft": draft }))["changed"], false);
}

/// Counting this far takes longer than anybody waits.
fn endless(draft: Option<&Value>) -> Value {
    let mut args = json!({ "command": "job.count", "args": { "to": 1_000_000_000_000_000u64 } });
    if let Some(d) = draft {
        args["draft"] = d.clone();
    }
    json!({ "name": "run_command", "arguments": args })
}

#[test]
fn long_work_can_be_stopped_and_is_never_heard_of_again() {
    let folder = Folder::with("stop", EXAMPLE);
    let mut client = Client::of(&folder.file());
    let running = client.ask("tools/call", endless(None));
    let waiting = client.ask("tools/call", json!({ "name": "open_project" }));
    // The server listens while it works.
    assert!(client.request("tools/list", json!({}))["result"].is_object());
    client.send(&json!({ "jsonrpc": "2.0", "id": running, "method": "tools/call", "params": { "name": "open_project", "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {} } } }));
    assert_eq!(client.next()["error"]["code"], -32600, "an id that is in use");
    client.send(&json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": running, "reason": "enough" } }));
    assert_eq!(client.next()["id"], waiting);

    let mut timed = endless(None);
    timed["arguments"]["seconds"] = json!(1);
    let counted = client.request("tools/call", timed)["result"]["content"][0]["text"].clone();
    assert!(counted.as_str().unwrap().contains("stoppedEarly"), "{counted}");

    // The input ends in the middle of long work: the server does not stay behind.
    client.ask("tools/call", endless(None));
    client.ask("tools/call", json!({ "name": "open_project" }));
    assert!(client.end().is_empty());
}

/// The commands of the other packages: a second layout, a track by hand and the safety analysis.
#[test]
fn an_agent_works_on_another_layout_and_only_suggests_in_a_safety_analysis() {
    let folder = Folder::with("layouts", include_str!("../../../ui/examples/configurations.electura"));
    let mut client = Client::of(&folder.file());
    let draft = client.open();
    let mut run = |command: &str, args: Value| client.tool("run_command", json!({ "command": command, "draft": draft, "args": args }));
    assert!(run("config.overview", json!({})).unwrap().contains("Small, no lights"));

    let small = |p: &Value| p["layouts"][0]["board"]["tracks"].as_array().unwrap().clone();
    let before = folder.project();
    let track = small(&before)[0].clone();
    let end = track["pts"].as_array().unwrap().last().unwrap().clone();
    let to = json!([end[0].as_f64().unwrap() + 0.3, end[1]]);
    let drawn = run("route.run", json!({ "config": "c2", "kind": "track", "net": track["net"], "layer": track["layer"], "at": end, "path": [{ "to": to }], "mode": "free" })).unwrap();
    assert!(drawn.contains("\"blocked\":null"), "{drawn}");

    let refused = run("fmeda.confirm", json!({ "refs": ["R1"] })).unwrap_err();
    assert!(refused.contains("for a person"), "{refused}");
    run("fmeda.draft", json!({})).unwrap();
    client.data("save_project", json!({ "draft": draft }));
    let after = folder.project();
    assert_eq!(small(&after).len(), small(&before).len() + 1, "on the layout of the configuration");
    let first = |p: &Value| p["board"]["tracks"].as_array().unwrap().iter().map(|t| t["id"].clone()).collect::<Vec<_>>();
    assert_eq!(first(&after), first(&before));
    assert_eq!(after["safety"]["parts"].as_object().unwrap().len(), 11);
    client.end();
    assert!(folder.is_tidy());

    let folder = Folder::with("safety", EXAMPLE);
    let mut client = Client::of(&folder.file());
    let draft = client.open();
    let judge = json!({ "refs": ["C1"], "goal": "light", "mode": "Short", "kind": "safe", "suggested": false });
    client.tool("run_command", json!({ "command": "fmeda.judge", "draft": draft, "args": judge })).unwrap();
    let result = client.data("run_command", json!({ "command": "fmeda.check", "draft": draft }));
    assert_eq!(result["issues"][0]["code"], "not-accepted", "{result}");

    // Nor by way of another copy, in which it says that somebody accepted it.
    client.data("save_project", json!({ "draft": draft }));
    let suggested = folder.project();
    let judged = |p: &Value| -> Vec<bool> {
        let modes = p["safety"]["parts"].as_object().unwrap().values().flat_map(|part| part["modes"].as_array().unwrap());
        modes.filter_map(|m| m["effects"].as_object()).flat_map(|e| e.values()).map(|e| e["suggested"] == true).collect()
    };
    let open = judged(&suggested).iter().filter(|s| **s).count();
    assert!(open > 0 && open < judged(&suggested).len(), "accepted ones stay accepted");
    let mut theirs = suggested.clone();
    for part in theirs["safety"]["parts"].as_object_mut().unwrap().values_mut() {
        for mode in part["modes"].as_array_mut().unwrap() {
            for effect in mode["effects"].as_object_mut().into_iter().flat_map(|e| e.values_mut()) {
                effect.as_object_mut().unwrap().remove("suggested");
            }
        }
    }
    assert!(judged(&theirs).iter().all(|s| !s));
    client.tool("run_command", json!({ "command": "diff.merge", "draft": draft, "args": { "base": suggested, "theirs": theirs } })).unwrap();
    client.data("save_project", json!({ "draft": draft }));
    assert_eq!(judged(&folder.project()), judged(&suggested));
    client.end();
}

#[test]
fn what_was_asked_before_the_input_ended_is_still_answered() {
    let folder = Folder::with("pipe", EXAMPLE);
    let mut client = Client::of(&folder.file());
    client.ask("tools/list", json!({}));
    client.ask("tools/call", json!({ "name": "open_project" }));
    assert_eq!(client.end().len(), 2);
}

#[test]
fn a_wrong_start_says_what_is_wrong() {
    let folder = Folder::with("start", "{\"format\": \"something else\"}");
    let start = |args: &[&Path]| {
        let mut server = Command::new(env!("CARGO_BIN_EXE_electura-mcp")).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let (mut out, mut err) = (String::new(), String::new());
        server.stdout.take().unwrap().read_to_string(&mut out).unwrap();
        server.stderr.take().unwrap().read_to_string(&mut err).unwrap();
        (server.wait().unwrap().code(), out, err)
    };
    for (args, says) in [
        (vec![], "give the project file"),
        (vec![folder.file(), folder.file()], "give the project file"),
        (vec![folder.0.join("missing.electura")], "cannot open"),
        (vec![folder.0.clone()], "cannot read"),
        (vec![folder.file()], "not an Electura project"),
    ] {
        let (code, out, err) = start(&args.iter().map(PathBuf::as_path).collect::<Vec<_>>());
        assert_eq!(code, Some(2), "{err}");
        assert!(out.is_empty() && err.contains(says), "{err}");
    }
    fs::write(folder.file(), EXAMPLE.replacen("\"version\": 1", "\"version\": 99", 1)).unwrap();
    assert!(start(&[&folder.file()]).2.contains("newer version"));
}
