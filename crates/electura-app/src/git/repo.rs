//! A project file in a git repository, by way of the `git` program of the user.
//!
//! Nothing here asks the user anything; [`super`] does, and calls this afterwards. What holds here:
//!
//! * Nothing is sent anywhere but by [`Repo::push`], and that never overwrites what is there.
//! * Nothing replaces the project file unless what was in it is in a commit.
//! * A sign-in reaches git in the environment of a request to the address it belongs to; it is not in
//!   the arguments, not in an address and not in a message.

use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Largest project file read from the history.
const MAX_FILE: usize = 256 * 1024 * 1024;

/// Why something did not happen. `kind` is for the interface: what it can offer.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Failure {
    pub kind: &'static str,
    pub message: String,
}

impl Failure {
    pub fn new(kind: &'static str, message: impl Into<String>) -> Failure {
        Failure { kind, message: message.into() }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Failure {
        Failure::new("other", message)
    }
}

type Result<T> = std::result::Result<T, Failure>;

fn other<T>(message: impl Into<String>) -> Result<T> {
    Err(Failure::new("other", message))
}

/// A sign-in and the address (scheme, host, port) it is for.
#[derive(Clone)]
pub struct SignIn {
    pub origin: String,
    pub secret: String,
}

/// The program, and what every call of it gets.
#[derive(Clone)]
pub struct Git {
    program: PathBuf,
    /// Extra environment, for tests that must not see the settings of this computer.
    env: Vec<(String, String)>,
}

struct Done {
    ok: bool,
    out: Vec<u8>,
    err: String,
}

impl Done {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.out).into_owned()
    }
    fn line(&self) -> String {
        self.text().trim().to_string()
    }
}

/// Where git is, without starting the stand-in that macOS has for it: that one opens an installer.
pub fn find_git() -> Option<PathBuf> {
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    // An app started from the desktop does not have the path of the terminal.
    let usual: &[&str] = if cfg!(windows) { &["C:\\Program Files\\Git\\cmd"] } else { &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] };
    dirs.extend(usual.iter().map(PathBuf::from));
    dirs.into_iter().filter(|d| d.is_absolute()).map(|d| d.join(name)).find(|p| p.is_file() && !is_stand_in(p))
}

fn is_stand_in(program: &Path) -> bool {
    cfg!(target_os = "macos") && program == Path::new("/usr/bin/git") && !Command::new("/usr/bin/xcode-select").arg("-p").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

impl Git {
    pub fn find() -> Result<Git> {
        match find_git() {
            Some(program) => Ok(Git { program, env: vec![] }),
            None => Err(Failure::new("no-git", "Electura uses the program git for this, and it is not on this computer. Install it from git-scm.com and try again.")),
        }
    }

    #[cfg(test)]
    pub fn with(program: PathBuf, env: Vec<(String, String)>) -> Git {
        Git { program, env }
    }

    /// A call of git in a folder, for who wants to watch over it. Its input is closed, and what it says
    /// can be read. `sign_in` only for what talks to another computer.
    pub fn command(&self, dir: &Path, args: &[&str], sign_in: Option<&SignIn>) -> Command {
        let mut c = Command::new(&self.program);
        c.arg("--no-pager").arg("-C").arg(dir);
        // Settings of a repository that would start programs or do more than was asked for.
        for setting in ["core.fsmonitor=false", "core.quotepath=false", "submodule.recurse=false", "push.followTags=false", "push.recurseSubmodules=no", "fetch.recurseSubmodules=no", "protocol.ext.allow=never", "http.lowSpeedLimit=1000", "http.lowSpeedTime=30", "advice.detachedHead=false", "gc.auto=0"] {
            c.arg("-c").arg(setting);
        }
        // Nobody sits at a terminal to answer.
        c.env("GIT_TERMINAL_PROMPT", "0").env("GCM_INTERACTIVE", "never").env("LC_ALL", "C").env("GIT_OPTIONAL_LOCKS", "0").env("GIT_EDITOR", "true").env("GIT_MERGE_AUTOEDIT", "no");
        for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_TRACE", "GIT_TRACE_CURL", "GIT_CURL_VERBOSE"] {
            c.env_remove(name);
        }
        if let Some(s) = sign_in {
            let key = format!("credential.{}.helper", s.origin);
            c.arg("-c").arg(format!("{key}="));
            c.arg("-c").arg(format!("{key}=!f() {{ if test \"$1\" = get; then echo username=x-access-token; echo \"password=$ELECTURA_SIGN_IN\"; fi; }}; f"));
            c.env("ELECTURA_SIGN_IN", &s.secret);
        }
        c.envs(self.env.iter().map(|(k, v)| (k, v)));
        c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // no console window
        c
    }

    /// Run git in a folder and wait for it.
    fn run(&self, dir: &Path, args: &[&str], sign_in: Option<&SignIn>, input: Option<&[u8]>) -> Result<Done> {
        let mut c = self.command(dir, args, sign_in);
        if input.is_some() {
            c.stdin(Stdio::piped());
        }
        let mut child = c.spawn().map_err(|e| Failure::new("no-git", format!("git cannot be started: {e}")))?;
        if let (Some(mut pipe), Some(data)) = (child.stdin.take(), input) {
            let data = data.to_vec();
            std::thread::spawn(move || drop(pipe.write_all(&data)));
        }
        let done = child.wait_with_output().map_err(|e| Failure::new("other", format!("git broke off: {e}")))?;
        let err = without_secrets(&String::from_utf8_lossy(&done.stderr), sign_in);
        Ok(Done { ok: done.status.success(), out: done.stdout, err })
    }
}

/// What git says, without a name or password in an address and without the sign-in.
fn without_secrets(text: &str, sign_in: Option<&SignIn>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("://") {
        let (before, after) = rest.split_at(i + 3);
        out += before;
        let end = after.find(|c: char| c == '/' || c.is_whitespace() || c == '\'').unwrap_or(after.len());
        rest = after[..end].rfind('@').map_or(after, |at| &after[at + 1..]);
    }
    out += rest;
    match sign_in {
        Some(s) if !s.secret.is_empty() => out.replace(&s.secret, "[your sign-in]"),
        _ => out,
    }
}

/// What went wrong, in words that help, from what git printed.
fn explain(done: &Done, what: &str) -> Failure {
    explained(&done.err, what)
}

/// The same for who ran git by [`Git::command`].
pub fn explained(err: &str, what: &str) -> Failure {
    let err = &without_secrets(err, None);
    let said = err.to_lowercase();
    let has = |list: &[&str]| list.iter().any(|w| said.contains(w));
    if has(&["could not read username", "could not read password", "authentication failed", "invalid username or", "permission denied (publickey", "terminal prompts disabled"]) {
        return Failure::new("sign-in", format!("{what} needs a sign-in that the repository accepts."));
    }
    if has(&["error: 403", "write access to repository not granted", "permission to"]) {
        return Failure::new("sign-in", format!("{what} was refused: your sign-in is not allowed to do this in the repository."));
    }
    if has(&["could not resolve host", "failed to connect", "couldn't connect", "connection timed out", "connection refused", "operation too slow", "network is unreachable"]) {
        return Failure::new("offline", format!("{what} did not work: the repository cannot be reached. Is there a connection to the internet?"));
    }
    if has(&["repository not found", "does not appear to be a git repository", "error: 404", "' not found"]) {
        return Failure::new("not-found", format!("{what} did not work: there is no repository at this address, or your sign-in may not see it."));
    }
    if has(&["non-fast-forward", "fetch first", "[rejected]"]) {
        return Failure::new("behind", "The repository has versions that you do not have yet. Get them first, then push.");
    }
    if has(&["please tell me who you are", "unable to auto-detect email", "empty ident"]) {
        return Failure::new("author", "Say who you are first: every version carries a name and an e-mail address.");
    }
    if has(&["would be overwritten", "unmerged", "index.lock", "not up to date"]) && !has(&["index.lock"]) {
        return Failure::new("dirty", format!("{what} would write over other files in the folder that are not in a version yet. Commit or put them aside first, with the git program you use for them."));
    }
    let lines: Vec<&str> = err.lines().filter(|l| !l.starts_with("hint:") && !l.trim().is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(4)..].join("\n");
    other::<()>(format!("{what} did not work: {}", if tail.is_empty() { "git gave no reason." } else { &tail })).unwrap_err()
}

// ---------------------------------------------------------------------------------------------
// Addresses

/// The address of a repository as it may be kept and shown: without a name and password in it.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Address {
    pub url: String,
    /// The page of the repository, for a repository on the web.
    pub web: Option<String>,
    /// Scheme, host and port, where a sign-in with a token is possible.
    pub origin: Option<String>,
}

pub fn address(url: &str) -> Address {
    let url = url.trim();
    let page = |host: &str, path: &str| format!("https://{host}/{}", path.trim_matches('/').trim_end_matches(".git"));
    if let Ok(mut u) = url::Url::parse(url) {
        let host = u.host_str().unwrap_or_default().to_string();
        match u.scheme() {
            "https" | "http" => {
                let _ = u.set_username("");
                let _ = u.set_password(None);
                u.set_query(None);
                u.set_fragment(None);
                let origin = u.origin().ascii_serialization();
                let web = (u.scheme() == "https").then(|| format!("{origin}/{}", u.path().trim_matches('/').trim_end_matches(".git")));
                return Address { url: u.to_string(), web, origin: Some(origin) };
            }
            "ssh" => {
                let _ = u.set_password(None);
                return Address { url: u.to_string(), web: Some(page(&host, u.path())), origin: None };
            }
            _ => {}
        }
    }
    // git@host:owner/name
    if let Some((host, path)) = url.split_once(':').filter(|(h, p)| h.contains('@') && !h.contains(['/', '\\']) && !p.starts_with('/')) {
        return Address { url: url.into(), web: Some(page(host.rsplit('@').next().unwrap_or(host), path)), origin: None };
    }
    Address { url: url.into(), web: None, origin: None }
}

/// An address the user typed, for a repository on another computer.
pub fn checked_address(url: &str) -> Result<Address> {
    let bad = |why: &str| Err(Failure::new("address", why));
    let url = url.trim();
    if url.starts_with('-') || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return bad("This is not the address of a repository.");
    }
    if let Ok(u) = url::Url::parse(url) {
        let local = matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if matches!(u.scheme(), "https" | "http") {
            if u.password().is_some() || !u.username().is_empty() {
                return bad("The address may not contain a name, password or token. Give the address of the page, and sign in below.");
            }
            if u.scheme() == "http" && !local {
                return bad("The address has to start with https://.");
            }
            if u.path().trim_matches('/').is_empty() {
                return bad("The address of a repository ends in its owner and name, such as https://github.com/owner/name.");
            }
            return Ok(address(url));
        }
        if u.scheme() == "ssh" && u.password().is_none() {
            return Ok(address(url));
        }
        return bad("Give the address of the repository's page, such as https://github.com/owner/name.");
    }
    let a = address(url);
    if a.web.is_none() {
        return bad("Give the address of the repository's page, such as https://github.com/owner/name.");
    }
    Ok(a)
}

// ---------------------------------------------------------------------------------------------
// The repository

/// The full path without links in it. Windows gives it a prefix (`\\?\`) that git does not understand.
pub fn real(path: &Path) -> std::io::Result<PathBuf> {
    let full = path.canonicalize()?;
    let bare = full.to_str().and_then(|p| p.strip_prefix(r"\\?\")).filter(|p| !p.starts_with("UNC")).map(PathBuf::from);
    Ok(bare.unwrap_or(full))
}

/// The folder of the repository a file is in, found without starting git: only a repository the user
/// has agreed to gets to run anything.
pub fn root_of(file: &Path) -> Option<PathBuf> {
    let file = real(file).ok()?;
    file.ancestors().skip(1).find(|d| d.join(".git").exists()).map(Path::to_path_buf)
}

pub struct Repo {
    git: Git,
    pub root: PathBuf,
    /// The project file, from the root, with '/' between the folders.
    file: String,
    sign_in: Option<SignIn>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    pub name: String,
    pub current: bool,
    /// Only in the repository it came from, not yet here.
    pub remote: bool,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Author {
    pub name: String,
    pub email: String,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The branch, or nothing when an old version is checked out.
    pub branch: Option<String>,
    pub branches: Vec<Branch>,
    /// The version the file is at; nothing before the first one.
    pub head: Option<String>,
    /// Whether the project differs from that version.
    pub changed: bool,
    /// Other files in the folder that are not in a version.
    pub others: usize,
    pub ahead: usize,
    pub behind: usize,
    /// Whether the branch is known in the other repository.
    pub published: bool,
    pub remote: Option<Address>,
    pub author: Option<Author>,
    /// A merge that another program began.
    pub merging: bool,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub id: String,
    /// The version it was made from; nothing for the first one.
    pub parent: Option<String>,
    pub author: String,
    /// ISO 8601.
    pub date: String,
    pub message: String,
    /// Not in the other repository yet.
    pub local: bool,
}

/// What another branch has that this one does not.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Incoming {
    /// `none`: nothing new. `forward`: only the other side went on. `merge`: both did.
    pub kind: &'static str,
    /// The version to take over.
    pub id: String,
    pub head: String,
    /// The project in it, and in the version both come from; nothing when it is not there.
    pub theirs: Option<String>,
    pub base: Option<String>,
    pub count: usize,
}

fn is_revision(id: &str) -> Result<()> {
    if (40..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(());
    }
    other("This is not a version.")
}

/// Text for a setting or a message, not something git would take for an option.
fn plain(text: &str, what: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() || text.starts_with('-') || text.chars().any(|c| c.is_control() || "<>".contains(c)) {
        return Err(Failure::new("author", format!("Give {what}.")));
    }
    Ok(text.to_string())
}

/// Whether two project files say the same, however they are written.
pub fn same_project(a: &str, b: &str) -> bool {
    use serde_json::Value;
    fn same(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
            (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
            (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w))),
            _ => a == b,
        }
    }
    a == b || matches!((serde_json::from_str(a), serde_json::from_str(b)), (Ok(a), Ok(b)) if same(&a, &b))
}

impl Repo {
    /// The repository `file` is in. `root` is the one the user agreed to.
    pub fn open(git: Git, root: &Path, file: &Path, sign_in: Option<SignIn>) -> Result<Repo> {
        let file = real(file).map_err(|e| Failure::new("other", format!("Could not read {}: {e}", file.display())))?;
        let inside = file.strip_prefix(root).map_err(|_| Failure::new("other", "The project is not in this repository."))?;
        let names: Option<Vec<&str>> = inside.components().map(|c| c.as_os_str().to_str()).collect();
        let file = names.filter(|n| !n.is_empty() && !n.contains(&".git")).ok_or_else(|| Failure::new("other", "The name of this file cannot be used in a repository."))?.join("/");
        Ok(Repo { git, root: root.to_path_buf(), file, sign_in })
    }

    /// Begin a repository in the folder of a file.
    pub fn create(git: Git, dir: &Path) -> Result<()> {
        let done = git.run(dir, &["init", "--quiet", "--initial-branch=main"], None, None)?;
        if done.ok { Ok(()) } else { Err(explain(&done, "Making the repository")) }
    }

    /// Copy a repository into a new folder.
    pub fn copy(git: &Git, url: &str, into: &Path, sign_in: Option<&SignIn>) -> Result<()> {
        if into.exists() {
            return other(format!("There is a folder {} already. Choose another place.", into.display()));
        }
        let parent = into.parent().ok_or_else(|| Failure::new("other", "This is not a folder."))?;
        let target = into.to_string_lossy();
        let done = git.run(parent, &["clone", "--quiet", "--no-recurse-submodules", "--", url, &target], sign_in, None)?;
        if done.ok { Ok(()) } else { Err(explain(&done, "Copying the repository")) }
    }

    /// Have another repository as it is now in the folder `into`, for reading only: the branch it begins
    /// with, without its history. What was in the folder goes, unless it is such a copy.
    pub fn follow(git: &Git, url: &str, into: &Path, sign_in: Option<&SignIn>) -> Result<()> {
        let what = "Getting the repository";
        let run = |dir: &Path, args: &[&str]| {
            let done = git.run(dir, args, sign_in, None)?;
            if done.ok { Ok(()) } else { Err(explain(&done, what)) }
        };
        if into.join(".git").is_dir() {
            run(into, &["fetch", "--quiet", "--depth=1", "--no-tags", "--", url, "HEAD"])?;
            return run(into, &["-c", "core.symlinks=false", "reset", "--quiet", "--hard", "FETCH_HEAD"]);
        }
        let parent = into.parent().ok_or_else(|| Failure::new("other", "This is not a folder."))?;
        // Made beside it first, so that one that broke off is not taken for a whole one.
        let new = into.with_extension("new");
        for old in [&new, &into.to_path_buf()] {
            let gone = std::fs::remove_dir_all(old);
            if let Some(e) = gone.err().filter(|e| e.kind() != std::io::ErrorKind::NotFound) {
                return other(format!("Could not clear {}: {e}", old.display()));
            }
        }
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        run(parent, &["clone", "--quiet", "--depth=1", "--no-tags", "--no-recurse-submodules", "-c", "core.symlinks=false", "--", url, &new.to_string_lossy()])?;
        std::fs::rename(&new, into).map_err(|e| Failure::new("other", format!("Could not keep the repository: {e}")))
    }

    pub fn with(mut self, sign_in: Option<SignIn>) -> Repo {
        self.sign_in = sign_in;
        self
    }

    /// The address of the repository this one goes with.
    pub fn remote(&self) -> Result<Option<Address>> {
        let name = self.remote_name(self.branch()?.as_deref())?;
        Ok(name.map(|n| self.ask(&["remote", "get-url", &n])).transpose()?.flatten().map(|u| address(&u)))
    }

    fn run(&self, args: &[&str]) -> Result<Done> {
        self.git.run(&self.root, args, None, None)
    }
    fn want(&self, args: &[&str], what: &str) -> Result<Done> {
        let done = self.run(args)?;
        if done.ok { Ok(done) } else { Err(explain(&done, what)) }
    }
    /// The first line of an answer, or nothing when git has none.
    fn ask(&self, args: &[&str]) -> Result<Option<String>> {
        let done = self.run(args)?;
        Ok(Some(done.line()).filter(|l| done.ok && !l.is_empty()))
    }
    fn path(&self) -> PathBuf {
        self.root.join(&self.file)
    }

    fn head(&self) -> Result<Option<String>> {
        self.ask(&["rev-parse", "--quiet", "--verify", "HEAD^{commit}"])
    }
    fn branch(&self) -> Result<Option<String>> {
        self.ask(&["symbolic-ref", "--quiet", "--short", "HEAD"])
    }
    /// Remote and branch there that the branch in use goes with.
    fn upstream(&self, branch: &str) -> Result<Option<(String, String)>> {
        let remote = self.ask(&["config", "--get", &format!("branch.{branch}.remote")])?;
        let there = self.ask(&["config", "--get", &format!("branch.{branch}.merge")])?;
        Ok(remote.filter(|r| r != ".").zip(there.and_then(|m| m.strip_prefix("refs/heads/").map(String::from))))
    }
    fn remote_name(&self, branch: Option<&str>) -> Result<Option<String>> {
        if let Some((remote, _)) = branch.map(|b| self.upstream(b)).transpose()?.flatten() {
            return Ok(Some(remote));
        }
        let all = self.run(&["remote"])?.text();
        Ok(all.lines().find(|r| *r == "origin").or_else(|| all.lines().next()).map(String::from))
    }

    /// The project file as it was in a version; nothing when that version does not have it.
    pub fn read(&self, id: &str) -> Result<Option<String>> {
        is_revision(id)?;
        let done = self.run(&["cat-file", "blob", &format!("{id}:{}", self.file)])?;
        if !done.ok {
            return Ok(None);
        }
        if done.out.len() > MAX_FILE {
            return other("This version of the project is too large.");
        }
        String::from_utf8(done.out).map(Some).map_err(|_| Failure::new("other", "This version of the file is not text."))
    }

    pub fn on_disk(&self) -> Result<String> {
        std::fs::read_to_string(self.path()).map_err(|e| Failure::new("other", format!("Could not read {}: {e}", self.path().display())))
    }
    fn write(&self, text: &str) -> Result<()> {
        std::fs::write(self.path(), text).map_err(|e| Failure::new("other", format!("Could not write {}: {e}", self.path().display())))
    }

    /// How things are. `text` is the project as it is in the window.
    pub fn status(&self, text: &str) -> Result<Status> {
        let (head, branch) = (self.head()?, self.branch()?);
        let kept = head.as_deref().map(|h| self.read(h)).transpose()?.flatten();
        let changed = !kept.as_deref().is_some_and(|k| same_project(k, text));
        let listed = self.want(&["status", "--porcelain=v1", "-z", "--no-renames", "--untracked-files=normal"], "Looking at the folder")?.text();
        let others = listed.split('\0').filter(|l| l.len() > 3 && l[3..] != self.file).count();
        let up = branch.as_deref().map(|b| self.upstream(b)).transpose()?.flatten();
        let there = match &up {
            Some((remote, b)) => self.ask(&["rev-parse", "--quiet", "--verify", &format!("refs/remotes/{remote}/{b}")])?,
            None => None,
        };
        let (mut ahead, mut behind) = (0, 0);
        if let (Some(there), Some(_)) = (&there, &head) {
            let counts = self.want(&["rev-list", "--left-right", "--count", &format!("HEAD...{there}")], "Comparing with the repository")?.line();
            let mut n = counts.split_whitespace().filter_map(|n| n.parse().ok());
            (ahead, behind) = (n.next().unwrap_or(0), n.next().unwrap_or(0));
        }
        let (user, email) = (self.ask(&["config", "--get", "user.name"])?, self.ask(&["config", "--get", "user.email"])?);
        Ok(Status {
            branches: self.branches(branch.as_deref())?,
            branch,
            head,
            changed,
            others,
            ahead,
            behind,
            published: there.is_some(),
            remote: self.remote()?,
            author: user.zip(email).map(|(name, email)| Author { name, email }),
            merging: self.ask(&["rev-parse", "--quiet", "--verify", "MERGE_HEAD"])?.is_some(),
        })
    }

    fn branches(&self, current: Option<&str>) -> Result<Vec<Branch>> {
        let all = self.want(&["for-each-ref", "--format=%(refname)", "refs/heads", "refs/remotes"], "Listing the branches")?.text();
        let mut out: Vec<Branch> = all.lines().filter_map(|l| l.strip_prefix("refs/heads/")).map(|n| Branch { name: n.into(), current: current == Some(n), remote: false }).collect();
        // A new repository has a branch before it has a version.
        if let Some(c) = current.filter(|c| !out.iter().any(|b| b.name == *c)) {
            out.push(Branch { name: c.into(), current: true, remote: false });
        }
        for name in all.lines().filter_map(|l| l.strip_prefix("refs/remotes/")?.split_once('/')).map(|(_, n)| n).filter(|n| *n != "HEAD") {
            if !out.iter().any(|b| b.name == name) {
                out.push(Branch { name: name.into(), current: false, remote: true });
            }
        }
        Ok(out)
    }

    /// The versions of the project file, the latest first.
    pub fn history(&self, count: usize, skip: usize) -> Result<Vec<Version>> {
        if self.head()?.is_none() {
            return Ok(vec![]);
        }
        let (n, skip) = (format!("--max-count={}", count.min(1000)), format!("--skip={skip}"));
        let log = self.want(&["log", "--format=%H%x1f%P%x1f%an%x1f%aI%x1f%B%x1e", &n, &skip, "HEAD", "--", &self.file], "Reading the history")?.text();
        let branch = self.branch()?;
        let up = branch.as_deref().map(|b| self.upstream(b)).transpose()?.flatten();
        let range = up.map(|(r, b)| format!("refs/remotes/{r}/{b}..HEAD"));
        let local: Option<Vec<String>> = match range {
            Some(r) => Some(self.run(&["rev-list", "--max-count=1000", &r])?).filter(|d| d.ok).map(|d| d.text().lines().map(String::from).collect()),
            None => None,
        };
        Ok(log
            .split('\u{1e}')
            .filter_map(|entry| {
                let mut f = entry.trim_start_matches('\n').splitn(5, '\u{1f}');
                let id = f.next().filter(|i| !i.is_empty())?.to_string();
                // After a merge, the branch it was made on comes first.
                let parent = f.next()?.split(' ').next().filter(|p| !p.is_empty()).map(String::from);
                let local = local.as_ref().is_none_or(|l| l.contains(&id));
                Some(Version { parent, author: f.next()?.into(), date: f.next()?.into(), message: f.next()?.trim().into(), id, local })
            })
            .collect())
    }

    /// Say who makes versions here, in the settings of this repository only.
    pub fn set_author(&self, name: &str, email: &str) -> Result<()> {
        let (name, email) = (plain(name, "a name")?, plain(email, "an e-mail address")?);
        if !email.contains('@') {
            return Err(Failure::new("author", "Give an e-mail address."));
        }
        self.want(&["config", "--local", "user.name", &name], "Keeping your name")?;
        self.want(&["config", "--local", "user.email", &email], "Keeping your address")?;
        Ok(())
    }

    /// Keep the project as a version. Only the project file goes into it, whatever else there is.
    /// `known` says whether a text on disk may be replaced because Electura put it there itself.
    pub fn commit(&self, text: &str, message: &str, known: &dyn Fn(&str) -> bool) -> Result<String> {
        self.not_merging()?;
        let message = message.trim();
        if message.is_empty() {
            return other("Say in a few words what changed.");
        }
        // Also when the file is as in the latest version: another program may have fetched that one, and
        // a version of an older window would take its changes back without a word.
        let disk = self.on_disk()?;
        if !same_project(&disk, text) && !known(&disk) {
            return Err(Failure::new("found", "The project file was changed outside this window, by another program or another window."));
        }
        self.write(text)?;
        self.want(&["add", "--force", "--", &self.file], "Making the version")?;
        let done = self.git.run(&self.root, &["commit", "--quiet", "--cleanup=whitespace", "--file=-", "--only", "--", &self.file], None, Some(message.as_bytes()))?;
        if !done.ok {
            let nothing = done.text().contains("nothing to commit") || done.text().contains("nothing added to commit") || done.text().contains("no changes added");
            return Err(if nothing { Failure::new("same", "Nothing has changed since the last version.") } else { explain(&done, "Making the version") });
        }
        self.head()?.ok_or_else(|| Failure::new("other", "The version was not made."))
    }

    fn not_merging(&self) -> Result<()> {
        if self.ask(&["rev-parse", "--quiet", "--verify", "MERGE_HEAD"])?.is_some() {
            return other("Another program began a merge in this repository. Finish it there first.");
        }
        Ok(())
    }

    /// Nothing may replace the project while it holds what is in no version: `text`, as it is in the
    /// window, and the file on disk.
    fn all_kept(&self, text: &str) -> Result<String> {
        self.not_merging()?;
        let head = self.head()?.ok_or_else(|| Failure::new("dirty", "Commit the project first."))?;
        let kept = self.read(&head)?;
        if !kept.as_deref().is_some_and(|k| same_project(k, text) && self.on_disk().is_ok_and(|d| same_project(k, &d))) {
            return Err(Failure::new("dirty", "The project has changes that are not in a version yet. Commit them first."));
        }
        // The same project written another way would stop git; the version has all of it.
        if !self.run(&["diff", "--quiet", "HEAD", "--", &self.file])?.ok {
            self.want(&["checkout", "--quiet", "HEAD", "--", &self.file], "Tidying the file")?;
        }
        Ok(head)
    }

    fn check_name(&self, name: &str) -> Result<()> {
        if name.starts_with('-') || !self.run(&["check-ref-format", "--branch", name])?.ok {
            return Err(Failure::new("name", "A branch has a name of letters, digits and - or /, without spaces."));
        }
        Ok(())
    }

    /// Begin a branch at the version in use, and use it. The project stays as it is.
    pub fn new_branch(&self, name: &str) -> Result<()> {
        self.not_merging()?;
        self.check_name(name)?;
        if self.branches(None)?.iter().any(|b| b.name == name) {
            return Err(Failure::new("name", format!("There is a branch {name} already.")));
        }
        if self.head()?.is_none() {
            return other("Commit the project first: a branch begins at a version.");
        }
        self.want(&["checkout", "--quiet", "-b", name, "--no-track"], "Making the branch")?;
        Ok(())
    }

    /// Use another branch. Returns the project in it.
    pub fn switch(&self, text: &str, name: &str) -> Result<String> {
        self.check_name(name)?;
        self.all_kept(text)?;
        let there = self.tip(name)?;
        if self.read(&there)?.is_none() {
            return other(format!("The branch {name} does not have this project in it."));
        }
        let local = self.branches(None)?.iter().any(|b| b.name == name && !b.remote);
        if local {
            self.want(&["checkout", "--quiet", name, "--"], "Changing the branch")?;
        } else {
            let remote = self.remote_name(None)?.unwrap_or_else(|| "origin".into());
            self.want(&["checkout", "--quiet", "-b", name, "--track", &format!("refs/remotes/{remote}/{name}")], "Changing the branch")?;
        }
        self.on_disk()
    }

    /// The latest version of a branch, here or in the other repository.
    fn tip(&self, name: &str) -> Result<String> {
        if let Some(id) = self.ask(&["rev-parse", "--quiet", "--verify", &format!("refs/heads/{name}^{{commit}}")])? {
            return Ok(id);
        }
        let remote = self.remote_name(None)?.unwrap_or_else(|| "origin".into());
        self.ask(&["rev-parse", "--quiet", "--verify", &format!("refs/remotes/{remote}/{name}^{{commit}}")])?.ok_or_else(|| Failure::new("name", format!("There is no branch {name}.")))
    }

    /// Say which repository this one goes with.
    pub fn set_remote(&self, url: &str) -> Result<Address> {
        let a = checked_address(url)?;
        let name = self.remote_name(self.branch()?.as_deref())?;
        match name {
            Some(n) => self.want(&["remote", "set-url", &n, &a.url], "Keeping the address")?,
            None => self.want(&["remote", "add", "origin", &a.url], "Keeping the address")?,
        };
        Ok(a)
    }

    /// The sign-in, where it belongs to the address of this remote.
    fn sign_in_for(&self, remote: &str) -> Result<Option<&SignIn>> {
        let origin = self.ask(&["remote", "get-url", remote])?.and_then(|u| address(&u).origin);
        Ok(self.sign_in.as_ref().filter(|s| Some(&s.origin) == origin.as_ref()))
    }

    /// Learn what is new in the other repository. Changes nothing here but that knowledge.
    pub fn fetch(&self) -> Result<()> {
        let Some(remote) = self.remote_name(self.branch()?.as_deref())? else {
            return Err(Failure::new("no-remote", "This repository does not go with one on another computer yet."));
        };
        let done = self.git.run(&self.root, &["fetch", "--quiet", "--no-tags", "--prune", "--", &remote], self.sign_in_for(&remote)?, None)?;
        if done.ok { Ok(()) } else { Err(explain(&done, "Getting new versions")) }
    }

    /// Send the versions of this branch. The one thing that changes another computer; never with force.
    pub fn push(&self) -> Result<()> {
        let branch = self.branch()?.ok_or_else(|| Failure::new("other", "No branch is in use."))?;
        if self.head()?.is_none() {
            return other("There is no version to push yet.");
        }
        let Some(remote) = self.remote_name(Some(&branch))? else {
            return Err(Failure::new("no-remote", "This repository does not go with one on another computer yet."));
        };
        let there = self.upstream(&branch)?.map_or(branch.clone(), |u| u.1);
        let what = format!("refs/heads/{branch}:refs/heads/{there}");
        let done = self.git.run(&self.root, &["push", "--quiet", "--no-force", "--set-upstream", "--", &remote, &what], self.sign_in_for(&remote)?, None)?;
        if done.ok { Ok(()) } else { Err(explain(&done, "Pushing")) }
    }

    /// What a branch has that this one does not; without a name, the same branch in the other repository.
    pub fn incoming(&self, branch: Option<&str>) -> Result<Incoming> {
        let head = self.head()?.ok_or_else(|| Failure::new("dirty", "Commit the project first."))?;
        let id = match branch {
            Some(name) => {
                self.check_name(name)?;
                self.tip(name)?
            }
            None => {
                let here = self.branch()?.ok_or_else(|| Failure::new("other", "No branch is in use."))?;
                let (remote, there) = match self.upstream(&here)? {
                    Some(u) => u,
                    None => (self.remote_name(None)?.unwrap_or_else(|| "origin".into()), here),
                };
                let Some(id) = self.ask(&["rev-parse", "--quiet", "--verify", &format!("refs/remotes/{remote}/{there}^{{commit}}")])? else {
                    return Ok(Incoming { kind: "none", id: head.clone(), head, theirs: None, base: None, count: 0 });
                };
                id
            }
        };
        let base = self.ask(&["merge-base", &head, &id])?;
        let kind = match &base {
            Some(b) if *b == id => "none",
            Some(b) if *b == head => "forward",
            _ => "merge",
        };
        let count = self.want(&["rev-list", "--count", &format!("{head}..{id}")], "Comparing the branches")?.line().parse().unwrap_or(0);
        Ok(Incoming { kind, theirs: self.read(&id)?, base: base.map(|b| self.read(&b)).transpose()?.flatten(), id, head, count })
    }

    /// Go on to a version that follows on this one. Returns the project in it.
    pub fn forward(&self, text: &str, id: &str) -> Result<String> {
        is_revision(id)?;
        self.all_kept(text)?;
        if self.read(id)?.is_none() {
            return other("The new version does not have this project in it any more. Use your git program to look at it.");
        }
        self.want(&["merge", "--quiet", "--ff-only", id], "Taking over the new versions")?;
        self.on_disk()
    }

    /// Join another version with this one. `mine` is the project as it is, `text` what came out of merging
    /// the two, and `head` the version that was made from. Everything else in the repository is merged by git; when it
    /// cannot, nothing is changed.
    pub fn merge(&self, mine: &str, id: &str, head: &str, text: &str, message: &str) -> Result<String> {
        is_revision(id)?;
        if self.all_kept(mine)? != head {
            return Err(Failure::new("moved", "The branch got a new version in the meantime. Start the merge again."));
        }
        let mut args = vec!["merge", "--quiet", "--no-commit", "--no-ff", "--no-verify-signatures"];
        if self.ask(&["merge-base", head, id])?.is_none() {
            args.push("--allow-unrelated-histories");
        }
        args.push(id);
        let begun = self.run(&args)?;
        let undo = |why: Failure| -> Result<String> {
            let _ = self.run(&["merge", "--abort"]);
            // Whatever git could undo, the project is as it was.
            if let Ok(Some(old)) = self.read(head) {
                if self.on_disk().map_or(true, |d| !same_project(&d, &old)) {
                    let _ = self.write(&old);
                }
            }
            Err(why)
        };
        if self.ask(&["rev-parse", "--quiet", "--verify", "MERGE_HEAD"])?.is_none() {
            return Err(explain(&begun, "Merging"));
        }
        let open = self.run(&["diff", "--name-only", "--diff-filter=U", "-z"])?.text();
        let open: Vec<&str> = open.split('\0').filter(|f| !f.is_empty() && *f != self.file).collect();
        if !open.is_empty() {
            let list = open.iter().take(5).copied().collect::<Vec<_>>().join(", ");
            return undo(Failure::new("others", format!("Other files were changed on both sides too: {list}. Merge the branches with your git program; Electura can merge the project alone.")));
        }
        let finish = || -> Result<String> {
            self.write(text)?;
            self.want(&["add", "--force", "--", &self.file], "Merging")?;
            let done = self.git.run(&self.root, &["commit", "--quiet", "--cleanup=whitespace", "--file=-"], None, Some(message.trim().as_bytes()))?;
            if done.ok { self.head()?.ok_or_else(|| Failure::new("other", "The version was not made.")) } else { Err(explain(&done, "Merging")) }
        };
        finish().or_else(undo)
    }
}

/// The project files in a folder and below it, as paths from it.
pub fn projects_in(dir: &Path) -> Vec<String> {
    fn look(dir: &Path, at: &str, depth: usize, out: &mut Vec<String>) {
        let mut list: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
        list.sort_by_key(|e| e.file_name());
        for e in list {
            let Some(name) = e.file_name().to_str().map(String::from) else { continue };
            let Ok(kind) = e.file_type() else { continue };
            if out.len() >= 200 || name == ".git" || name == "node_modules" {
                continue;
            }
            if kind.is_dir() && depth < 6 {
                look(&e.path(), &format!("{at}{name}/"), depth + 1, out);
            } else if kind.is_file() && name.ends_with(".electura") {
                out.push(format!("{at}{name}"));
            }
        }
    }
    let mut out = Vec::new();
    look(dir, "", 0, &mut out);
    out
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
