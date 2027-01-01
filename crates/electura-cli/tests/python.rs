//! The scripts in Python (`crates/electura-plugin/python`), run as a user runs them: with the program
//! this test was built with, on a copy of an example project.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)
}

/// Python on this computer. Without it these tests say so and pass, but not where all tests have to run.
fn python() -> Option<&'static str> {
    let works = |name: &&str| Command::new(name).args(["-c", "import sys; sys.exit(sys.version_info < (3, 8))"]).output().is_ok_and(|o| o.status.success());
    let found = ["python3", "python"].into_iter().find(works);
    assert!(found.is_some() || std::env::var_os("CI").is_none(), "there is no Python 3.8 or later here");
    if found.is_none() {
        eprintln!("skipped: no Python 3.8 or later");
    }
    found
}

/// A folder with a copy of an example, gone after the test.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let dir = std::env::temp_dir().join(format!("electura-python-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A name that is not plain letters, as people have.
        std::fs::copy(repo("ui/examples/configurations.electura"), dir.join("mijn ontwerp é.electura")).unwrap();
        Place(dir)
    }
    fn project(&self) -> PathBuf {
        self.0.join("mijn ontwerp é.electura")
    }
    fn read(&self, path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }
    fn run(&self, python: &str, script: &str, args: &[&str]) -> Output {
        let script = if script.ends_with(".py") { vec![repo("crates/electura-plugin/python").join(script).into_os_string()] } else { vec!["-c".into(), script.into()] };
        Command::new(python).current_dir(&self.0).args(script).args(args)
            .env("ELECTURA", env!("CARGO_BIN_EXE_electura")).env("PYTHONPATH", repo("crates/electura-plugin/python")).env("PYTHONDONTWRITEBYTECODE", "1").env("PYTHONIOENCODING", "utf-8")
            .output().unwrap()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn said(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

#[test]
fn the_examples_do_what_the_plugins_do() {
    let Some(py) = python() else { return };
    let place = Place::new("examples");
    let file = place.project();
    let (path, before) = (file.to_str().unwrap(), place.read(&file));

    let o = place.run(py, "examples/parts_check.py", &[path]);
    assert!(said(&o).contains("no part number to order it by") && o.status.code() == Some(0), "{}", said(&o));

    let o = place.run(py, "examples/parts_list.py", &[path, "parts.md"]);
    let text = std::fs::read_to_string(place.0.join("parts.md")).unwrap_or_else(|e| panic!("{e}: {}", said(&o)));
    assert!(text.contains("| Quantity | Parts |") && !text.contains('\r') && text.lines().count() > 5, "{text}");

    let refs: Vec<&str> = before["board"]["components"].as_array().unwrap().iter().take(3).map(|c| c["ref"].as_str().unwrap()).collect();
    let ring = [&[path, "--middle", "50", "40", "--radius", "8", "--parts"][..], &refs].concat();
    let o = place.run(py, "examples/ring.py", &ring);
    assert!(o.status.success(), "{}", said(&o));
    let after = place.read(&file);
    for c in after["board"]["components"].as_array().unwrap().iter().filter(|c| refs.contains(&c["ref"].as_str().unwrap())) {
        let (x, y) = (c["x"].as_f64().unwrap() - 50.0, c["y"].as_f64().unwrap() - 40.0);
        assert!((x.hypot(y) - 8.0).abs() < 0.01, "{c}");
    }
    assert_eq!(after["sheets"], before["sheets"], "the rest is as it was");
    assert_eq!(std::fs::read_dir(&place.0).unwrap().count(), 2, "nothing is left beside it");
}

#[test]
fn a_script_hears_what_went_wrong_and_goes_on() {
    let Some(py) = python() else { return };
    let place = Place::new("errors");
    let script = r#"
import electura, sys
with electura.open(sys.argv[1]) as p:
    before = p.copy()
    for cmd, args in [("no.such", {}), ("design.edit", {"edits": [{"op": "remove", "items": ["X99"]}]})]:
        try:
            p.call(cmd, **args)
        except electura.Error as err:
            print("error:", err)
    assert p.data == before
    skipped = p.accept(p.call("board.renumber"))
    assert skipped == [] and p.data["name"] == before["name"]
    print("version", p.core.call("version"))
try:
    electura.open("not there.electura")
except OSError:
    print("no file")
try:
    electura.Core("not-a-program")
except electura.Error as err:
    print(err)
"#;
    let o = place.run(py, script, &[place.project().to_str().unwrap()]);
    let text = said(&o);
    assert!(o.status.success(), "{text}");
    assert!(text.matches("error:").count() == 2 && text.contains("X99") && text.contains(env!("CARGO_PKG_VERSION")) && text.contains("no file") && text.contains("cannot be started"), "{text}");
}

#[test]
fn a_plugin_is_packed_and_described() {
    let place = Place::new("pack");
    let electura = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_electura")).current_dir(&place.0).args(args).output().unwrap();
    // The smallest module with what a plugin needs: a memory, el_alloc and el_call.
    let bare = b"\0asm\x01\0\0\0\x01\x0c\x02\x60\x01\x7f\x01\x7f\x60\x02\x7f\x7f\x01\x7f\x03\x03\x02\0\x01\x05\x03\x01\0\x01\x07\x1f\x03\x06memory\x02\0\x08el_alloc\0\0\x07el_call\0\x01\x0a\x0b\x02\x04\0\x41\0\x0b\x04\0\x41\0\x0b";
    std::fs::write(place.0.join("bare.wasm"), bare).unwrap();
    std::fs::copy(repo("crates/electura-plugin/examples/ring/plugin.json"), place.0.join("plugin.json")).unwrap();
    assert!(said(&electura(&["plugin", "show", "bare.wasm"])).contains("description"), "without a description it is no plugin");
    let o = electura(&["plugin", "pack", "plugin.json", "bare.wasm", "-o", "ring.wasm"]);
    assert!(o.status.success(), "{}", said(&o));
    let shown = said(&electura(&["plugin", "show", "ring.wasm"]));
    assert!(shown.contains("Install the plugin “Ring”") && shown.contains("propose changes"), "{shown}");
    assert!(electura(&["plugin", "release", "ring.wasm"]).status.success());
    let release = place.read(&place.0.join("electura-plugin.json"));
    assert!(release["file"] == "ring.wasm" && release["plugin"]["id"] == "ring" && release["size"].as_u64() > Some(100), "{release}");
}
