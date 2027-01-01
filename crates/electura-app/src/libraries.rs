//! KiCad's libraries on this computer: where they are, what is in them, and one symbol, footprint or
//! model at a time for the page.
//!
//! The page never names a place on the disk. It can use a folder that was found here or that the user
//! picked in a dialog, and ask for things in it by library and name; what such a name leads to has to
//! be inside that folder. Nothing in the folder is changed. An index of it is kept with the data of the
//! app, and so are libraries that were downloaded, which happens from fixed addresses only.

use crate::archive::{self, Limits};
use electura_kicad::index::{self, Index};
use serde::{Deserialize, Serialize};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

/// Goes up when the index is written in another way.
const INDEX_FORMAT: u32 = 1;
/// Largest library, footprint or model that is read.
const LARGEST: u64 = 64_000_000;
/// The release of KiCad's libraries that is downloaded, and where from.
const RELEASE: &str = "10.0.8";
const SOURCE: &str = "https://gitlab.com/kicad/libraries";
const HOST: &str = "gitlab.com";
const PARTS: [(&str, &str); 2] = [("symbols", "kicad-symbols"), ("footprints", "kicad-footprints")];
const MODELS: &str = "kicad-packages3D";
const UNPACKED: Limits = Limits { file: LARGEST, files: 100_000, all: 2_000_000_000 };

/// One piece of work at a time, and whether the download is to end.
#[derive(Default)]
pub struct Libraries {
    working: Mutex<()>,
    stop: AtomicBool,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "camelCase")]
enum Kind {
    Installed,
    #[default]
    Chosen,
    Downloaded,
}

/// What the user decided. Kept with the settings of the app.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
struct Choice {
    folder: Option<PathBuf>,
    kind: Kind,
    /// Get a model from KiCad's site when a board first needs it. Only with downloaded libraries.
    models_online: bool,
}

/// The folders of a set of libraries. Any of them may be missing.
#[derive(Default, Debug, Clone, PartialEq)]
struct Place {
    symbols: Option<PathBuf>,
    footprints: Option<PathBuf>,
    models: Option<PathBuf>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    path: PathBuf,
    version: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Used {
    path: PathBuf,
    kind: Kind,
    version: String,
    symbols: bool,
    footprints: bool,
    models: bool,
    models_online: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    found: Vec<Found>,
    used: Option<Used>,
    /// What a download would get, for the question beforehand.
    release: &'static str,
    source: &'static str,
}

// ---- where they are --------------------------------------------------------------------------------------

/// Places where KiCad puts its libraries, by system.
fn usual() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if cfg!(target_os = "macos") {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        for apps in [Some(PathBuf::from("/Applications")), home.map(|h| h.join("Applications"))].into_iter().flatten() {
            out.extend(["KiCad/KiCad.app", "KiCad.app"].map(|a| apps.join(a).join("Contents/SharedSupport")));
        }
    } else if cfg!(windows) {
        for base in ["ProgramFiles", "LOCALAPPDATA"].into_iter().filter_map(std::env::var_os).map(PathBuf::from) {
            let base = if base.ends_with("Local") { base.join("Programs") } else { base };
            // A folder for each version, the latest first.
            let mut versions = folders(&base.join("KiCad"));
            versions.sort_by_key(|p| std::cmp::Reverse(p.file_name().and_then(|n| n.to_str()?.parse::<f64>().ok()).map_or(0, |v| (v * 100.0) as i64)));
            out.extend(versions.into_iter().map(|v| v.join("share/kicad")));
        }
    } else {
        out.extend(["/usr/share/kicad", "/usr/local/share/kicad", "/var/lib/flatpak/app/org.kicad.KiCad/current/active/files/share/kicad"].map(PathBuf::from));
    }
    out
}

fn folders(dir: &Path) -> Vec<PathBuf> {
    let list = std::fs::read_dir(dir).into_iter().flatten().flatten();
    list.map(|e| e.path()).filter(|p| p.is_dir()).collect()
}

fn holds(dir: &Path, endings: &[&str]) -> bool {
    std::fs::read_dir(dir).is_ok_and(|list| list.flatten().any(|e| endings.iter().any(|x| e.path().extension().is_some_and(|y| y == *x))))
}

/// The libraries in a folder: that of an installed KiCad, of the app itself on a Mac, one with the
/// three folders side by side, or one that is such a folder itself.
fn look(dir: &Path) -> Option<Place> {
    const WHAT: [(&[&str], &[&str]); 3] = [
        (&["symbols", "kicad-symbols"], &["kicad_sym", "kicad_symdir"]),
        (&["footprints", "modules", "kicad-footprints"], &["pretty"]),
        (&["3dmodels", "packages3d", "kicad-packages3D"], &["3dshapes"]),
    ];
    for root in [dir.to_path_buf(), dir.join("Contents/SharedSupport"), dir.join("share/kicad")] {
        let [symbols, footprints, models] = WHAT.map(|(names, endings)| names.iter().map(|n| root.join(n)).chain([root.clone()]).find(|d| holds(d, endings)));
        let place = Place { symbols, footprints, models };
        if place != Place::default() {
            return Some(place);
        }
    }
    None
}

/// The version of KiCad that wrote the libraries.
fn version(place: &Place) -> String {
    let inside = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path());
    let ends = |p: &Path, with: &str| p.extension().is_some_and(|e| e == with);
    // A library is a file, or a folder with a file for each symbol.
    let files = place.symbols.iter().flat_map(|d| inside(d)).filter_map(|p| if ends(&p, "kicad_symdir") { inside(&p).find(|f| ends(f, "kicad_sym")) } else { Some(p).filter(|p| ends(p, "kicad_sym")) });
    let of = |path: PathBuf| -> Option<String> {
        let mut head = Vec::new();
        std::fs::File::open(path).ok()?.take(400).read_to_end(&mut head).ok()?;
        let head = String::from_utf8_lossy(&head);
        let (v, _) = head.split_once("(generator_version \"")?.1.split_once('"')?;
        Some(v.chars().take(12).collect())
    };
    files.take(20).find_map(of).unwrap_or_default()
}

fn found() -> Vec<Found> {
    usual().into_iter().filter_map(|path| { let place = look(&path)?; place.symbols.is_some().then(|| Found { version: version(&place), path }) }).collect()
}

// ---- what the app keeps ------------------------------------------------------------------------------------

fn choice_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(|e| e.to_string())?.join("libraries.json"))
}

fn data(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("kicad"))
}

fn choice(app: &AppHandle) -> Result<Choice, String> {
    Ok(std::fs::read_to_string(choice_file(app)?).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

fn choose(app: &AppHandle, choice: &Choice) -> Result<(), String> {
    write(&choice_file(app)?, serde_json::to_string_pretty(choice).unwrap_or_default().as_bytes()).map_err(|e| format!("Could not keep the choice of libraries: {e}"))
}

fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, data)
}

fn state(app: &AppHandle) -> Result<State, String> {
    let c = choice(app)?;
    let used = c.folder.as_deref().and_then(|f| Some((f, look(f)?)));
    Ok(State {
        found: found(),
        used: used.map(|(path, p)| Used { path: path.to_path_buf(), kind: c.kind, version: version(&p), symbols: p.symbols.is_some(), footprints: p.footprints.is_some(), models: p.models.is_some(), models_online: c.models_online }),
        release: RELEASE,
        source: SOURCE,
    })
}

fn place(app: &AppHandle) -> Result<Place, String> {
    choice(app)?.folder.as_deref().and_then(look).ok_or_else(|| "The folder with KiCad's libraries is not there any more. Choose it again.".into())
}

// ---- reading ------------------------------------------------------------------------------------------------

/// Is this the name of one thing in a folder, and no way out of it?
fn plain(name: &str) -> bool {
    !name.is_empty() && name.len() <= 250 && !name.starts_with('.') && !name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
}

/// A file inside `root`, by the names that lead to it. `None` when there is none.
fn read(root: &Path, way: &[&str]) -> Result<Option<String>, String> {
    if !way.iter().all(|n| plain(n)) {
        return Err("This is no name of something in a library.".into());
    }
    let path = way.iter().fold(root.to_path_buf(), |p, n| p.join(n));
    // Links may lead anywhere, so what counts is where they end.
    let (Ok(path), Ok(root)) = (path.canonicalize(), root.canonicalize()) else { return Ok(None) };
    if !path.starts_with(&root) || !path.is_file() {
        return Ok(None);
    }
    let size = path.metadata().map_or(u64::MAX, |m| m.len());
    if size > LARGEST {
        return Err(format!("{} is too large to be read.", way.join("/")));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Could not read {}: {e}", way.join("/")))?;
    Ok(Some(String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())))
}

/// The text of a symbol library, which is a file or a folder with a file for each symbol.
fn symbols(root: &Path, library: &str) -> Result<Option<String>, String> {
    if let Some(text) = read(root, &[&format!("{library}.kicad_sym")])? {
        return Ok(Some(text));
    }
    let folder = format!("{library}.kicad_symdir");
    let mut names: Vec<String> = std::fs::read_dir(root.join(&folder)).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.ends_with(".kicad_sym")).collect();
    if names.is_empty() {
        return Ok(None);
    }
    names.sort();
    let (mut texts, mut size) = (Vec::new(), 0);
    for name in &names {
        texts.extend(read(root, &[&folder, name])?);
        size += texts.last().map_or(0, String::len) as u64;
        if size > LARGEST {
            return Err(format!("{library} is too large to be read."));
        }
    }
    index::join(texts.iter().map(String::as_str)).map(Some)
}

fn named(dir: &Path, endings: &[&str]) -> Vec<String> {
    let list = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok());
    let mut out: Vec<String> = list.filter_map(|n| { let (stem, end) = n.rsplit_once('.')?; (endings.contains(&end) && plain(stem)).then(|| stem.to_string()) }).collect();
    out.sort();
    out.dedup();
    out
}

/// What the files look like from outside: another index is needed when this is another.
fn fingerprint(p: &Place) -> String {
    let mut all: Vec<String> = Vec::new();
    for dir in [&p.symbols, &p.footprints].into_iter().flatten() {
        all.push(dir.to_string_lossy().into_owned());
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            // Asked of the file itself: the list of a folder on Windows can be behind with its times.
            let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
            let time = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
            all.push(format!("{} {} {time}", e.file_name().to_string_lossy(), m.len()));
        }
    }
    all.sort();
    format!("{INDEX_FORMAT} {} {:016x}", env!("CARGO_PKG_VERSION"), crate::files::fingerprint(&all.join("\n")))
}

/// Read every library. Those that cannot be read are left out. `said(done, all)` is called as it goes.
fn build(p: &Place, said: &(dyn Fn(usize, usize) + Sync)) -> Index {
    enum Task<'a> {
        Symbols(&'a Path, String),
        Footprints(&'a Path, String),
    }
    let mut tasks: Vec<Task> = Vec::new();
    if let Some(dir) = &p.symbols {
        tasks.extend(named(dir, &["kicad_sym", "kicad_symdir"]).into_iter().map(|n| Task::Symbols(dir, n)));
    }
    if let Some(dir) = &p.footprints {
        tasks.extend(named(dir, &["pretty"]).into_iter().map(|n| Task::Footprints(dir, n)));
    }
    let (next, done, out) = (AtomicUsize::new(0), AtomicUsize::new(0), Mutex::new(Index::default()));
    let work = || {
        while let Some(task) = tasks.get(next.fetch_add(1, Ordering::Relaxed)) {
            match task {
                Task::Symbols(dir, name) => {
                    let rows = symbols(dir, name).ok().flatten().and_then(|t| index::symbols(&t).ok()).unwrap_or_default();
                    if !rows.is_empty() {
                        out.lock().unwrap_or_else(|e| e.into_inner()).symbols.insert(name.clone(), rows);
                    }
                }
                Task::Footprints(dir, library) => {
                    let folder = format!("{library}.pretty");
                    let one = |name: &String| index::footprint(name, &read(dir, &[&folder, &format!("{name}.kicad_mod")]).ok()??).ok();
                    let rows: Vec<_> = named(&dir.join(&folder), &["kicad_mod"]).iter().filter_map(one).collect();
                    if !rows.is_empty() {
                        out.lock().unwrap_or_else(|e| e.into_inner()).footprints.insert(library.clone(), rows);
                    }
                }
            }
            said(done.fetch_add(1, Ordering::Relaxed) + 1, tasks.len());
        }
    };
    // Half of the processor: the window is to stay usable.
    let hands = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 8);
    std::thread::scope(|s| (0..hands).for_each(|_| { s.spawn(work); }));
    out.into_inner().unwrap_or_else(|e| e.into_inner())
}

/// The index as it was kept, or a new one.
fn indexed(p: &Place, kept: &Path, said: &(dyn Fn(usize, usize) + Sync)) -> Result<String, String> {
    let print = fingerprint(p);
    if let Some((first, rest)) = std::fs::read_to_string(kept).ok().as_deref().and_then(|t| t.split_once('\n')) {
        if first == print {
            return Ok(rest.to_string());
        }
    }
    let index = serde_json::to_string(&build(p, said)).map_err(|e| e.to_string())?;
    // Without room to keep it, it is made again the next time.
    let _ = write(kept, format!("{print}\n{index}").as_bytes());
    Ok(index)
}

// ---- downloading ----------------------------------------------------------------------------------------------

/// GET an address on KiCad's host. It may send us on, but only to itself.
fn get(url: &url::Url, seconds: u64) -> Result<Option<ureq::Response>, String> {
    let agent = ureq::AgentBuilder::new().redirects(0).timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(seconds)).build();
    let mut url = url.clone();
    for _ in 0..4 {
        let res = match agent.get(url.as_str()).set("user-agent", "Electura").call() {
            Ok(res) => res,
            Err(ureq::Error::Status(404, _)) => return Ok(None),
            Err(ureq::Error::Status(code, _)) => return Err(format!("{} answered with {code}.", url.host_str().unwrap_or(""))),
            Err(e) => return Err(format!("{} cannot be reached: {}.", url.host_str().unwrap_or(""), e.kind())),
        };
        if !(300..400).contains(&res.status()) {
            return Ok(Some(res));
        }
        let next = res.header("location").and_then(|l| url.join(l).ok()).ok_or("The server sends us on, but not where to.")?;
        if (next.scheme(), next.host_str(), next.port()) != (url.scheme(), url.host_str(), url.port()) {
            return Err(format!("{} sends us on to {}, where Electura does not go.", url.host_str().unwrap_or(""), next.host_str().unwrap_or("another place")));
        }
        url = next;
    }
    Err("The server keeps sending us on.".into())
}

/// Counts what goes through, tells it, and ends when it is told to.
struct Counting<'a, R> {
    from: R,
    bytes: u64,
    told: u64,
    say: &'a dyn Fn(u64),
    stop: &'a AtomicBool,
}

impl<R: Read> Read for Counting<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(io::Error::other("Stopped."));
        }
        let n = self.from.read(out)?;
        self.bytes += n as u64;
        if self.bytes - self.told > 250_000 {
            self.told = self.bytes;
            (self.say)(self.bytes);
        }
        Ok(n)
    }
}

/// Where a file of an archive belongs, without the folder everything in it is in; `None` for what is
/// no library.
fn inside(name: &str) -> Option<PathBuf> {
    let way: Vec<&str> = name.split('/').skip(1).collect();
    let fits = match way[..] {
        [file] => file.ends_with(".kicad_sym") || matches!(file, "LICENSE.md" | "README.md"),
        [folder, file] => (folder.ends_with(".kicad_symdir") && file.ends_with(".kicad_sym")) || (folder.ends_with(".pretty") && file.ends_with(".kicad_mod")),
        _ => false,
    };
    (fits && way.iter().all(|n| plain(n))).then(|| way.iter().collect())
}

/// Get the symbols and footprints of a release into `to`, in place of what was there. Until both are
/// there and hold something, what was there stays.
fn download(source: &str, release: &str, to: &Path, say: &dyn Fn(&str, u64), stop: &AtomicBool) -> Result<(), String> {
    let new = to.join("new");
    let clean = |dir: &Path| match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(format!("Could not clear {}: {e}", dir.display())),
        _ => Ok(()),
    };
    clean(&new)?;
    let run = || -> Result<(), String> {
        for (what, project) in PARTS {
            let url = url::Url::parse(&format!("{source}/{project}/-/archive/{release}/{project}-{release}.tar.gz")).map_err(|e| e.to_string())?;
            let res = get(&url, 60)?.ok_or_else(|| format!("KiCad's site has no {what} of release {release} any more."))?;
            let from = Counting { from: res.into_reader(), bytes: 0, told: 0, say: &|n| say(what, n), stop };
            let mut count = 0;
            archive::unpack(from, &UNPACKED, |n| inside(n).is_some(), |name, data| {
                let Some(path) = inside(name) else { return Ok(()) };
                count += usize::from(!name.ends_with(".md"));
                write(&new.join(what).join(path), &data)
            })
            .map_err(|e| format!("The {what} did not arrive: {e}"))?;
            if count == 0 {
                return Err(format!("The {what} that arrived are no libraries."));
            }
        }
        for (what, _) in PARTS {
            clean(&to.join(what))?;
            std::fs::rename(new.join(what), to.join(what)).map_err(|e| format!("Could not put the {what} in their place: {e}"))?;
        }
        Ok(())
    };
    let done = run();
    let _ = clean(&new);
    done
}

/// One model from KiCad's site, kept in `to`.
fn fetch_model(source: &str, release: &str, to: &Path, folder: &str, file: &str) -> Result<Option<String>, String> {
    let mut url = url::Url::parse(source).map_err(|e| e.to_string())?;
    url.path_segments_mut().map_err(|()| "Bad address".to_string())?.extend([MODELS, "-", "raw", release, folder, file]);
    let Some(res) = get(&url, 30)? else { return Ok(None) };
    let mut text = String::new();
    res.into_reader().take(LARGEST).read_to_string(&mut text).map_err(|e| format!("{file} did not arrive: {e}"))?;
    if !text.starts_with("ISO-10303-21") {
        return Ok(None);
    }
    let _ = write(&to.join(folder).join(file), text.as_bytes());
    Ok(Some(text))
}

// ---- commands ---------------------------------------------------------------------------------------------------

async fn blocking<T: Send + 'static>(app: AppHandle, work: impl FnOnce(&AppHandle) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || work(&app)).await.map_err(|e| e.to_string())?
}

/// The same for what may take long and must not run twice at the same time.
async fn alone<T: Send + 'static>(app: AppHandle, work: impl FnOnce(&AppHandle) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    blocking(app, move |app| {
        let all = app.state::<Libraries>();
        let _one = all.working.lock().unwrap_or_else(|e| e.into_inner());
        work(app)
    })
    .await
}

#[tauri::command]
pub async fn libraries_state(app: AppHandle) -> Result<State, String> {
    blocking(app, state).await
}

/// Use the libraries of a KiCad that was found here, or with no path those in a folder the user picks.
#[tauri::command]
pub async fn libraries_use(app: AppHandle, path: Option<PathBuf>) -> Result<State, String> {
    blocking(app, move |app| {
        let (folder, kind) = match path {
            Some(p) if found().iter().any(|f| f.path == p) => (p, Kind::Installed),
            Some(_) => return Err("KiCad was not found there.".into()),
            None => {
                let Some(picked) = app.dialog().file().set_title("The folder with KiCad's libraries").blocking_pick_folder() else { return state(app) };
                (picked.into_path().map_err(|e| e.to_string())?, Kind::Chosen)
            }
        };
        if look(&folder).is_none() {
            return Err("There are no KiCad libraries in this folder. It has to hold the folders symbols and footprints, or be one of them.".into());
        }
        choose(app, &Choice { folder: Some(folder), kind, models_online: false })?;
        state(app)
    })
    .await
}

/// Stop using them. What was downloaded is deleted; any other folder stays as it is.
#[tauri::command]
pub async fn libraries_forget(app: AppHandle) -> Result<State, String> {
    alone(app, |app| {
        let _ = std::fs::remove_file(data(app)?.join("index"));
        if choice(app)?.kind == Kind::Downloaded {
            for what in ["symbols", "footprints", "3dmodels"] {
                match std::fs::remove_dir_all(data(app)?.join(what)) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(format!("Could not delete the downloaded libraries: {e}")),
                    _ => {}
                }
            }
        }
        choose(app, &Choice::default())?;
        state(app)
    })
    .await
}

#[derive(Serialize, Clone)]
struct Going {
    what: String,
    done: u64,
    all: u64,
}

/// Names and descriptions of all symbols and footprints, see `electura_kicad::index`.
#[tauri::command]
pub async fn libraries_index(app: AppHandle) -> Result<Response, String> {
    alone(app, |app| {
        let say = |done: usize, all: usize| { let _ = app.emit("libraries", Going { what: "index".into(), done: done as u64, all: all as u64 }); };
        Ok(Response::new(indexed(&place(app)?, &data(app)?.join("index"), &say)?.into_bytes()))
    })
    .await
}

/// A `.kicad_sym` text with one symbol and those it is derived from.
#[tauri::command]
pub async fn libraries_symbol(app: AppHandle, library: String, name: String) -> Result<String, String> {
    blocking(app, move |app| {
        let missing = || format!("The library {library} is not there any more.");
        let text = symbols(&place(app)?.symbols.ok_or_else(missing)?, &library)?.ok_or_else(missing)?;
        index::excerpt(&text, &name)
    })
    .await
}

/// The text of a `.kicad_mod` file.
#[tauri::command]
pub async fn libraries_footprint(app: AppHandle, library: String, name: String) -> Result<Option<String>, String> {
    blocking(app, move |app| match place(app)?.footprints {
        Some(root) => read(&root, &[&format!("{library}.pretty"), &format!("{name}.kicad_mod")]),
        None => Ok(None),
    })
    .await
}

/// The text of a STEP file by its name in a footprint, `Package_SO.3dshapes/SO-8.step`.
#[tauri::command]
pub async fn libraries_model(app: AppHandle, file: String) -> Result<Option<String>, String> {
    blocking(app, move |app| {
        let Some((folder, name)) = file.split_once('/').filter(|(f, n)| f.ends_with(".3dshapes") && (n.ends_with(".step") || n.ends_with(".stp"))) else { return Ok(None) };
        let c = choice(app)?;
        let Some(place) = c.folder.as_deref().and_then(look) else { return Ok(None) };
        if let Some(text) = place.models.as_deref().map(|root| read(root, &[folder, name])).transpose()?.flatten() {
            return Ok(Some(text));
        }
        if c.kind != Kind::Downloaded || !c.models_online || !plain(folder) || !plain(name) {
            return Ok(None);
        }
        fetch_model(SOURCE, RELEASE, &data(app)?.join("3dmodels"), folder, name)
    })
    .await
}

/// Download KiCad's symbols and footprints. The page asks the user first; what it can choose is only
/// whether models may be fetched later, one at a time.
#[tauri::command]
pub async fn libraries_download(app: AppHandle, models: bool) -> Result<State, String> {
    alone(app, move |app| {
        let all = app.state::<Libraries>();
        all.stop.store(false, Ordering::Relaxed);
        let to = data(app)?;
        let say = |what: &str, bytes: u64| { let _ = app.emit("libraries", Going { what: what.into(), done: bytes, all: 0 }); };
        debug_assert!(SOURCE.starts_with(&format!("https://{HOST}/")));
        download(SOURCE, RELEASE, &to, &say, &all.stop)?;
        choose(app, &Choice { folder: Some(to), kind: Kind::Downloaded, models_online: models })?;
        state(app)
    })
    .await
}

#[tauri::command]
pub fn libraries_stop(all: tauri::State<'_, Libraries>) {
    all.stop.store(true, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::tests::packed;
    use std::io::Write;

    const SYMBOLS: &str = "(kicad_symbol_lib (generator_version \"10.0\") (symbol \"A\" (property \"Description\" \"first\")) (symbol \"B\" (extends \"A\")))";
    const FOOTPRINT: &str = "(footprint \"F\" (descr \"one pad\") (pad \"1\" smd rect))";

    struct Temp(PathBuf);
    impl Temp {
        fn new(name: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("electura-libraries-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
        fn file(&self, name: &str, text: &str) {
            write(&self.0.join(name), text.as_bytes()).unwrap();
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn filled(name: &str) -> Temp {
        let t = Temp::new(name);
        t.file("symbols/Lib.kicad_sym", SYMBOLS);
        t.file("symbols/Split.kicad_symdir/A.kicad_sym", "(kicad_symbol_lib (symbol \"A\"))");
        t.file("symbols/Split.kicad_symdir/B.kicad_sym", "(kicad_symbol_lib (symbol \"B\" (extends \"A\")))");
        t.file("symbols/Broken.kicad_sym", "(kicad_symbol_lib");
        t.file("footprints/Pack.pretty/F.kicad_mod", FOOTPRINT);
        t.file("3dmodels/Pack.3dshapes/F.step", "ISO-10303-21;");
        t.file("secret.kicad_sym", "no");
        t
    }

    #[test]
    fn libraries_are_found_in_any_of_their_folders() {
        let t = filled("look");
        let whole = look(&t.0).unwrap();
        assert_eq!((whole.symbols.as_deref(), whole.models.as_deref()), (Some(&*t.0.join("symbols")), Some(&*t.0.join("3dmodels"))));
        assert_eq!(look(&t.0.join("footprints")), Some(Place { footprints: Some(t.0.join("footprints")), ..Default::default() }));
        assert_eq!(look(&t.0.join("3dmodels/Pack.3dshapes")), None);
        assert_eq!(look(&t.0.join("nowhere")), None);
    }

    #[test]
    fn nothing_outside_the_folder_is_read() {
        let t = filled("outside");
        let root = t.0.join("symbols");
        assert!(read(&root, &["Lib.kicad_sym"]).unwrap().is_some());
        assert_eq!(read(&root, &["Other.kicad_sym"]).unwrap(), None);
        for bad in ["../secret.kicad_sym", "..", ".hidden", "a\\b", "C:x", "", "a\0b"] {
            assert!(read(&root, &[bad]).is_err(), "{bad:?}");
        }
        assert!(symbols(&root, "../secret").is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(t.0.join("secret.kicad_sym"), root.join("Link.kicad_sym")).unwrap();
            assert_eq!(read(&root, &["Link.kicad_sym"]).unwrap(), None, "a link out of it leads nowhere");
        }
    }

    #[test]
    fn the_index_is_kept_until_something_changes() {
        let t = filled("index");
        let (place, kept) = (look(&t.0).unwrap(), t.0.join("kept/index"));
        let built = AtomicUsize::new(0);
        let get = || -> Index { serde_json::from_str(&indexed(&look(&t.0).unwrap(), &kept, &|_, _| { built.fetch_add(1, Ordering::Relaxed); }).unwrap()).unwrap() };
        let first = get();
        assert_eq!(first.symbols.keys().collect::<Vec<_>>(), ["Lib", "Split"], "one that is broken is left out");
        assert_eq!((first.symbols["Lib"][1].1.as_str(), first.footprints["Pack"][0].3), ("first", 1));
        let steps = built.load(Ordering::Relaxed);
        assert_eq!(get(), first);
        assert_eq!(built.load(Ordering::Relaxed), steps, "the second time it was there");
        t.file("symbols/New.kicad_sym", "(kicad_symbol_lib (symbol \"C\"))");
        assert!(get().symbols.contains_key("New"));
        assert!(symbols(place.symbols.as_deref().unwrap(), "Split").unwrap().unwrap().contains("extends"));
        assert_eq!(version(&place), "10.0");
        let split = Temp::new("split");
        split.file("symbols/Lib.kicad_symdir/A.kicad_sym", SYMBOLS);
        assert_eq!(version(&look(&split.0).unwrap()), "10.0");
    }

    /// Answers each request with what `reply` says: a status line and headers, and the contents.
    fn server(reply: impl Fn(&str) -> (String, Vec<u8>) + Send + 'static) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut head = Vec::new();
                let mut byte = [0];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n > 0) {
                    head.push(byte[0]);
                }
                let asked = String::from_utf8_lossy(&head).split(' ').nth(1).unwrap_or("").to_string();
                let (head, body) = reply(&asked);
                let _ = write!(stream, "HTTP/1.1 {head}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(&body);
                crate::net::hang_up(&stream);
            }
        });
        address
    }

    #[test]
    fn a_release_is_downloaded_and_takes_the_place_of_the_last() {
        let t = Temp::new("download");
        let symbols = packed(&[("kicad-symbols-1/Lib.kicad_symdir/A.kicad_sym", b"(kicad_symbol_lib (symbol \"A\"))".to_vec()), ("kicad-symbols-1/LICENSE.md", b"terms".to_vec()), ("kicad-symbols-1/run.sh", b"no".to_vec())], "-6");
        let footprints = packed(&[("kicad-footprints-1/Pack.pretty/F.kicad_mod", FOOTPRINT.into())], "-6");
        let url = server(move |asked| match asked {
            "/kicad-symbols/-/archive/1/kicad-symbols-1.tar.gz" => ("302 Found\r\nlocation: /there".into(), Vec::new()),
            "/there" => ("200 OK".into(), symbols.clone()),
            "/kicad-footprints/-/archive/1/kicad-footprints-1.tar.gz" => ("200 OK".into(), footprints.clone()),
            "/kicad-symbols/-/archive/2/kicad-symbols-2.tar.gz" => ("200 OK".into(), symbols[..symbols.len() / 2].to_vec()),
            "/kicad-symbols/-/archive/3/kicad-symbols-3.tar.gz" => ("302 Found\r\nlocation: http://example.com/x".into(), Vec::new()),
            "/kicad-packages3D/-/raw/1/Pack.3dshapes/F%20%23.step" => ("200 OK".into(), b"ISO-10303-21;".to_vec()),
            "/kicad-packages3D/-/raw/1/Pack.3dshapes/page.step" => ("200 OK".into(), b"<html>".to_vec()),
            _ => ("404 Not Found".into(), Vec::new()),
        });
        let (go, stop) = (AtomicBool::new(false), AtomicBool::new(true));
        download(&url, "1", &t.0, &|_, _| {}, &go).unwrap();
        let place = look(&t.0).unwrap();
        assert!(build(&place, &|_, _| {}).symbols.contains_key("Lib"));
        assert!(t.0.join("symbols/LICENSE.md").exists() && !t.0.join("symbols/run.sh").exists() && !t.0.join("new").exists());
        let failed = |release: &str, stop: &AtomicBool| download(&url, release, &t.0, &|_, _| {}, stop).unwrap_err();
        assert!(failed("2", &go).contains("did not arrive"));
        assert!(failed("3", &go).contains("example.com"));
        assert!(failed("4", &go).contains("no symbols of release 4"));
        assert!(failed("1", &stop).contains("Stopped"));
        assert!(look(&t.0) == Some(place) && !t.0.join("new").exists(), "what was there is still there");

        let models = t.0.join("3dmodels");
        let model = |file: &str| fetch_model(&url, "1", &models, "Pack.3dshapes", file).unwrap();
        assert!(model("F #.step").is_some() && models.join("Pack.3dshapes/F #.step").exists());
        assert_eq!((model("page.step"), model("none.step")), (None, None));
    }

    #[test]
    fn an_archive_writes_only_libraries_and_only_inside() {
        assert_eq!(inside("top/A.pretty/b.kicad_mod"), Some(PathBuf::from("A.pretty/b.kicad_mod")));
        for bad in ["top/../A.kicad_sym", "top/A.pretty/../../x.kicad_mod", "/A.pretty/..\\x.kicad_mod", "A.kicad_sym", "top/A/b.kicad_mod", "top/x.exe", "top/.kicad_sym"] {
            assert_eq!(inside(bad), None, "{bad}");
        }
    }

    /// How long the real libraries take: `cargo test -p electura-app --release kicad_installed -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs KiCad"]
    fn kicad_installed_is_found_and_indexed() {
        let t = Temp::new("installed");
        let all = found();
        let place = look(&all[0].path).unwrap();
        for _ in 0..2 {
            let start = std::time::Instant::now();
            let text = indexed(&place, &t.0.join("index"), &|_, _| {}).unwrap();
            println!("KiCad {}: {} kB in {} ms", all[0].version, text.len() / 1000, start.elapsed().as_millis());
            let index: Index = serde_json::from_str(&text).unwrap();
            assert!(index.symbols.values().map(Vec::len).sum::<usize>() > 20_000);
        }
    }

    /// The real download, and what it has against the installed KiCad. It fetches 24 MB
    /// from KiCad's site, so it does nothing unless `ELECTURA_DOWNLOAD_TO` names a folder for them.
    #[test]
    #[ignore = "downloads KiCad's libraries"]
    fn the_real_release_arrives() {
        let Some(to) = std::env::var_os("ELECTURA_DOWNLOAD_TO").map(PathBuf::from) else { return };
        let last = std::cell::RefCell::new(std::collections::BTreeMap::new());
        let start = std::time::Instant::now();
        download(SOURCE, RELEASE, &to, &|what, n| { last.borrow_mut().insert(what.to_string(), n); }, &AtomicBool::new(false)).unwrap();
        println!("{:?} bytes in {} s", last.borrow(), start.elapsed().as_secs());
        let place = look(&to).unwrap();
        let start = std::time::Instant::now();
        let got = build(&place, &|_, _| {});
        println!("version {:?}, indexed in {} ms", version(&place), start.elapsed().as_millis());
        assert!(RELEASE.starts_with(&version(&place)) && !version(&place).is_empty());
        let count = |i: &Index| (i.symbols.len(), i.symbols.values().map(Vec::len).sum::<usize>(), i.footprints.len(), i.footprints.values().map(Vec::len).sum::<usize>());
        println!("libraries, symbols, libraries, footprints: {:?}", count(&got));
        assert!(count(&got).1 > 20_000 && count(&got).3 > 15_000);
        for kicad in found() {
            let theirs = build(&look(&kicad.path).unwrap(), &|_, _| {});
            println!("KiCad {}: {:?}", kicad.version, count(&theirs));
            let lacking = |a: &Index, b: &Index| -> Vec<String> {
                let names = |i: &Index| -> std::collections::BTreeSet<String> { i.symbols.iter().flat_map(|(l, r)| r.iter().map(move |r| format!("{l}:{}", r.0))).chain(i.footprints.iter().flat_map(|(l, r)| r.iter().map(move |r| format!("{l}:{}", r.0)))).collect() };
                names(a).difference(&names(b)).cloned().collect()
            };
            let (more, fewer) = (lacking(&got, &theirs), lacking(&theirs, &got));
            println!("only downloaded: {} {:?}\nonly installed: {} {:?}", more.len(), &more[..more.len().min(10)], fewer.len(), &fewer[..fewer.len().min(10)]);
        }
    }
}
