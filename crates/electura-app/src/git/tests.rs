//! With repositories in a temporary folder and without the settings of this computer.

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

static COUNT: AtomicUsize = AtomicUsize::new(0);

impl Place {
    fn new() -> Place {
        let dir = std::env::temp_dir().join(format!("electura-git-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("empty"), "").unwrap();
        Place(real(&dir).unwrap())
    }
    fn git(&self) -> Git {
        let at = |n: &str| self.0.join(n).to_string_lossy().into_owned();
        let env = [("GIT_CONFIG_GLOBAL", at("empty")), ("GIT_CONFIG_NOSYSTEM", "1".into()), ("HOME", at("")), ("USERPROFILE", at("")), ("XDG_CONFIG_HOME", at(""))];
        Git::with(find_git().expect("git is needed for these tests"), env.map(|(k, v)| (k.to_string(), v)).to_vec())
    }
    /// Run git by hand, as another person or program would.
    fn by_hand(&self, dir: &str, args: &[&str]) -> String {
        let done = self.git().run(&self.0.join(dir), args, None, None).unwrap();
        assert!(done.ok, "{args:?}: {}", done.err);
        done.line()
    }
    /// A clone of `hub` with a name set.
    fn clone(&self, name: &str) -> Repo {
        Repo::copy(&self.git(), &self.0.join("hub").to_string_lossy(), &self.0.join(name), None).unwrap();
        self.repo(name)
    }
    fn repo(&self, name: &str) -> Repo {
        let root = self.0.join(name);
        if !root.join("board.electura").exists() {
            std::fs::write(root.join("board.electura"), project("new")).unwrap();
        }
        let r = Repo::open(self.git(), &root, &root.join("board.electura"), None).unwrap();
        r.set_author(name, &format!("{name}@example.com")).unwrap();
        r
    }
    /// A repository to push to, and one working copy with a pushed version of the project.
    fn pair(&self) -> Repo {
        std::fs::create_dir(self.0.join("hub")).unwrap();
        self.by_hand("hub", &["init", "--quiet", "--bare", "--initial-branch=main"]);
        std::fs::create_dir(self.0.join("ann")).unwrap();
        Repo::create(self.git(), &self.0.join("ann")).unwrap();
        let ann = self.repo("ann");
        self.by_hand("ann", &["remote", "add", "origin", &self.0.join("hub").to_string_lossy()]);
        ann.commit(&project("1k"), "First", &|_| true).unwrap();
        ann.push().unwrap();
        ann
    }
    fn hub(&self) -> Option<String> {
        self.git().run(&self.0.join("hub"), &["rev-parse", "--quiet", "--verify", "refs/heads/main"], None, None).ok().filter(|d| d.ok).map(|d| d.line())
    }
}

fn project(value: &str) -> String {
    format!("{{\"format\":\"electura-project\",\"value\":\"{value}\"}}\n")
}

#[test]
fn a_version_has_the_project_and_nothing_else() {
    let place = Place::new();
    let ann = place.pair();
    std::fs::write(place.0.join("ann/notes.txt"), "secret").unwrap();
    std::fs::write(place.0.join("ann/staged.txt"), "mine to commit").unwrap();
    place.by_hand("ann", &["add", "staged.txt"]);
    let s = ann.status(&project("2k")).unwrap();
    assert_eq!((s.changed, s.others, s.ahead, s.branch.as_deref()), (true, 2, 0, Some("main")));
    let id = ann.commit(&project("2k"), "Bigger R1\n\n# with a line like a comment", &|_| true).unwrap();
    assert_eq!(place.by_hand("ann", &["show", "--name-only", "--format=", "HEAD"]), "board.electura");
    assert!(place.by_hand("ann", &["status", "--porcelain"]).contains("A  staged.txt"), "still as it was");
    let s = ann.status(&project("2k")).unwrap();
    assert_eq!((s.changed, s.ahead, s.behind, s.published, s.head.as_deref()), (false, 1, 0, true, Some(id.as_str())));
    let h = ann.history(10, 0).unwrap();
    assert_eq!(h.iter().map(|v| (v.message.as_str(), v.local)).collect::<Vec<_>>(), [("Bigger R1\n\n# with a line like a comment", true), ("First", false)]);
    assert_eq!((h[0].author.as_str(), ann.history(1, 1).unwrap()[0].id == h[1].id), ("ann", true));
    assert_eq!((h[0].parent.as_ref(), &h[1].parent), (Some(&h[1].id), &None));
    assert_eq!(ann.read(&h[1].id).unwrap(), Some(project("1k")));
    assert_eq!(ann.commit(&project("2k"), "Again", &|_| true).unwrap_err().kind, "same");
    assert!(ann.commit(&project("3k"), "  ", &|_| true).is_err());
    // The same project written another way is no change.
    assert!(!ann.status("{ \"value\": \"2k\", \"format\": \"electura-project\" }").unwrap().changed);
}

#[test]
fn only_push_changes_the_other_repository() {
    let place = Place::new();
    let ann = place.pair();
    let first = place.hub();
    ann.commit(&project("2k"), "Second", &|_| true).unwrap();
    ann.status(&project("2k")).unwrap();
    ann.fetch().unwrap();
    ann.history(5, 0).unwrap();
    ann.incoming(None).unwrap();
    ann.new_branch("try").unwrap();
    ann.commit(&project("3k"), "Third", &|_| true).unwrap();
    ann.switch(&project("3k"), "main").unwrap();
    let other = ann.incoming(Some("try")).unwrap();
    assert_eq!((other.kind, other.count), ("forward", 1));
    assert_eq!(ann.forward(&project("2k"), &other.id).unwrap(), project("3k"));
    assert_eq!(place.hub(), first, "nothing was sent");
    assert_eq!(place.by_hand("hub", &["branch"]).lines().count(), 1);
    ann.push().unwrap();
    assert_eq!(place.hub(), ann.head().unwrap());
    assert_eq!(place.by_hand("hub", &["branch"]).lines().count(), 1, "one branch at a time");
}

#[test]
fn push_never_writes_over_what_is_there() {
    let place = Place::new();
    let ann = place.pair();
    let ben = place.clone("ben");
    ben.commit(&project("5k"), "From Ben", &|_| true).unwrap();
    ben.push().unwrap();
    let there = place.hub();
    ann.commit(&project("2k"), "From Ann", &|_| true).unwrap();
    // Even when the settings of the repository ask for it.
    place.by_hand("ann", &["config", "remote.origin.push", "+refs/heads/*:refs/heads/*"]);
    assert_eq!(ann.push().unwrap_err().kind, "behind");
    assert_eq!(place.hub(), there);
}

#[test]
fn both_went_on_and_the_project_is_merged_by_electura() {
    let place = Place::new();
    let ann = place.pair();
    let ben = place.clone("ben");
    std::fs::write(place.0.join("ben/readme.md"), "Hello").unwrap();
    place.by_hand("ben", &["add", "readme.md"]);
    place.by_hand("ben", &["commit", "--quiet", "-m", "Readme"]);
    ben.commit(&project("5k"), "From Ben", &|_| true).unwrap();
    ben.push().unwrap();
    ann.commit(&project("2k"), "From Ann", &|_| true).unwrap();
    ann.fetch().unwrap();
    assert_eq!(ann.status(&project("2k")).map(|s| (s.ahead, s.behind)).unwrap(), (1, 2));
    let i = ann.incoming(None).unwrap();
    assert_eq!((i.kind, i.count, i.theirs.clone(), i.base.clone()), ("merge", 2, Some(project("5k")), Some(project("1k"))));
    ann.merge(&project("2k"), &i.id, &i.head, &project("merged"), "Merge").unwrap();
    assert_eq!(ann.on_disk().unwrap(), project("merged"));
    assert_eq!(std::fs::read_to_string(place.0.join("ann/readme.md")).unwrap(), "Hello");
    assert_eq!(place.by_hand("ann", &["rev-list", "--parents", "--max-count=1", "HEAD"]).split(' ').count(), 3);
    assert_eq!(ann.incoming(None).unwrap().kind, "none");
    ann.push().unwrap();
    // And Ben only has to follow.
    ben.fetch().unwrap();
    let i = ben.incoming(None).unwrap();
    assert_eq!((i.kind, ben.forward(&project("5k"), &i.id).unwrap()), ("forward", project("merged")));
}

#[test]
fn nothing_is_replaced_that_is_in_no_version() {
    let place = Place::new();
    let ann = place.pair();
    let ben = place.clone("ben");
    ben.commit(&project("5k"), "From Ben", &|_| true).unwrap();
    ben.push().unwrap();
    ann.new_branch("side").unwrap();
    ann.commit(&project("side"), "Side", &|_| true).unwrap();
    ann.switch(&project("side"), "main").unwrap();
    ann.fetch().unwrap();
    let i = ann.incoming(None).unwrap();
    // Changed in the window; changed on disk.
    std::fs::write(ann.path(), project("on disk")).unwrap();
    for (window, disk) in [("in the window", "1k"), ("1k", "on disk"), ("on disk", "on disk")] {
        std::fs::write(ann.path(), project(disk)).unwrap();
        let w = project(window);
        assert_eq!(ann.switch(&w, "side").unwrap_err().kind, "dirty");
        assert_eq!(ann.forward(&w, &i.id).unwrap_err().kind, "dirty");
        assert_eq!(ann.merge(&w, &i.id, &i.head, &project("x"), "m").unwrap_err().kind, "dirty");
        assert_eq!(ann.on_disk().unwrap(), project(disk));
    }
    // Nor does a version of what is in the window, unless Electura or the user knows what is on disk.
    let e = ann.commit(&project("in the window"), "Mine", &|_| false).unwrap_err();
    assert_eq!((e.kind, ann.on_disk().unwrap()), ("found", project("on disk")));
    ann.commit(&project("in the window"), "Mine", &|disk| disk == project("on disk")).unwrap();
    assert_eq!(ann.on_disk().unwrap(), project("in the window"));
}

#[test]
fn a_merge_that_cannot_be_finished_leaves_everything_as_it_was() {
    let place = Place::new();
    let ann = place.pair();
    std::fs::write(place.0.join("ann/notes.txt"), "one\n").unwrap();
    place.by_hand("ann", &["add", "notes.txt"]);
    place.by_hand("ann", &["commit", "--quiet", "-m", "Notes"]);
    ann.push().unwrap();
    let ben = place.clone("ben");
    for (who, repo) in [("ben", &ben), ("ann", &ann)] {
        std::fs::write(place.0.join(who).join("notes.txt"), who).unwrap();
        place.by_hand(who, &["add", "notes.txt"]);
        place.by_hand(who, &["commit", "--quiet", "-m", "Notes"]);
        repo.commit(&project(who), who, &|_| true).unwrap();
    }
    ben.push().unwrap();
    ann.fetch().unwrap();
    let i = ann.incoming(None).unwrap();
    let e = ann.merge(&project("ann"), &i.id, &i.head, &project("merged"), "Merge").unwrap_err();
    assert!(e.kind == "others" && e.message.contains("notes.txt"), "{e:?}");
    let s = ann.status(&project("ann")).unwrap();
    assert_eq!((s.changed, s.others, s.merging, s.head), (false, 0, false, Some(i.head.clone())));
    assert_eq!(std::fs::read_to_string(place.0.join("ann/notes.txt")).unwrap(), "ann");
    // Nor when the branch went on meanwhile.
    ann.commit(&project("later"), "Later", &|_| true).unwrap();
    assert_eq!(ann.merge(&project("later"), &i.id, &i.head, &project("merged"), "Merge").unwrap_err().kind, "moved");
}

#[test]
fn a_repository_that_began_elsewhere_can_be_joined() {
    let place = Place::new();
    std::fs::create_dir(place.0.join("hub")).unwrap();
    place.by_hand("hub", &["init", "--quiet", "--bare", "--initial-branch=main"]);
    // As a hosting service makes it: with a readme.
    std::fs::create_dir(place.0.join("web")).unwrap();
    place.by_hand("web", &["init", "--quiet", "--initial-branch=main"]);
    std::fs::write(place.0.join("web/README.md"), "# Board").unwrap();
    place.by_hand("web", &["add", "README.md"]);
    place.by_hand("web", &["-c", "user.name=w", "-c", "user.email=w@example.com", "commit", "--quiet", "-m", "Initial"]);
    place.by_hand("web", &["push", "--quiet", &place.0.join("hub").to_string_lossy(), "main"]);
    std::fs::create_dir(place.0.join("ann")).unwrap();
    Repo::create(place.git(), &place.0.join("ann")).unwrap();
    let ann = place.repo("ann");
    let s = ann.status(&project("1k")).unwrap();
    assert_eq!((s.head, s.branch.as_deref(), s.changed, s.remote, ann.history(5, 0).unwrap().len()), (None, Some("main"), true, None, 0));
    assert_eq!(ann.push().unwrap_err().kind, "other");
    ann.commit(&project("1k"), "First", &|_| true).unwrap();
    assert_eq!(ann.push().unwrap_err().kind, "no-remote");
    place.by_hand("ann", &["remote", "add", "origin", &place.0.join("hub").to_string_lossy()]);
    assert_eq!(ann.push().unwrap_err().kind, "behind");
    ann.fetch().unwrap();
    let i = ann.incoming(None).unwrap();
    assert_eq!((i.kind, &i.theirs, &i.base), ("merge", &None, &None));
    ann.merge(&project("1k"), &i.id, &i.head, &project("1k"), "Join").unwrap();
    assert!(place.0.join("ann/README.md").exists());
    ann.push().unwrap();
    assert_eq!(place.hub(), ann.head().unwrap());
}

#[test]
fn branches_from_elsewhere_and_names() {
    let place = Place::new();
    let ann = place.pair();
    ann.new_branch("feature/usb").unwrap();
    ann.commit(&project("usb"), "USB", &|_| true).unwrap();
    ann.push().unwrap();
    let ben = place.clone("ben");
    let names = |s: Status| s.branches.into_iter().map(|b| (b.name, b.current, b.remote)).collect::<Vec<_>>();
    assert_eq!(names(ben.status(&project("1k")).unwrap()), [("main".into(), true, false), ("feature/usb".into(), false, true)]);
    assert_eq!(ben.switch(&project("1k"), "feature/usb").unwrap(), project("usb"));
    assert_eq!(ben.switch(&project("usb"), "main").unwrap(), project("1k"));
    for bad in ["-d", "a b", "a..b", "", "--orphan", "x.lock"] {
        assert_eq!(ben.new_branch(bad).unwrap_err().kind, "name", "{bad}");
    }
    assert!(ben.new_branch("main").unwrap_err().message.contains("already"));
    assert!(ben.switch(&project("1k"), "nowhere").is_err());
    for bad in ["HEAD", "--all", "main", "0123"] {
        assert!(ben.read(bad).is_err() && ben.forward(&project("1k"), bad).is_err(), "{bad}");
    }
    // A branch without the project is not used, for the window could not show it.
    place.by_hand("ben", &["checkout", "--quiet", "--orphan", "docs"]);
    place.by_hand("ben", &["rm", "--quiet", "-rf", "."]);
    std::fs::write(place.0.join("ben/x"), "x").unwrap();
    place.by_hand("ben", &["add", "x"]);
    place.by_hand("ben", &["commit", "--quiet", "-m", "Docs"]);
    place.by_hand("ben", &["checkout", "--quiet", "main"]);
    assert!(ben.switch(&project("1k"), "docs").unwrap_err().message.contains("does not have this project"));
    assert_eq!(ben.on_disk().unwrap(), project("1k"));
}

#[test]
fn addresses_never_hold_a_secret() {
    let a = address("https://me:ghp_secret@github.com/owner/name.git?x=1");
    assert_eq!((a.url.as_str(), a.web.as_deref(), a.origin.as_deref()), ("https://github.com/owner/name.git", Some("https://github.com/owner/name"), Some("https://github.com")));
    assert_eq!(address("git@github.com:owner/name.git").web.as_deref(), Some("https://github.com/owner/name"));
    assert_eq!(address("ssh://git@github.com/owner/name").web.as_deref(), Some("https://github.com/owner/name"));
    assert_eq!(address("/srv/hub").web, None);
    for good in ["https://github.com/owner/name", "git@github.com:owner/name.git", "http://localhost:3000/a/b"] {
        assert!(checked_address(good).is_ok(), "{good}");
    }
    for bad in ["https://token@github.com/o/n", "https://a:b@github.com/o/n", "http://github.com/o/n", "https://github.com", "--upload-pack=x", "ext::sh -c x", "/etc", "file:///etc", "../x", "C:\\x", "ssh://a:b@h/x", "words here"] {
        assert!(checked_address(bad).is_err(), "{bad}");
    }
    let s = SignIn { origin: "https://github.com".into(), secret: "ghp_secret".into() };
    assert_eq!(without_secrets("fatal: 'https://u:p@h/x' and https://ghp_secret@h ghp_secret a@b", Some(&s)), "fatal: 'https://h/x' and https://h [your sign-in] a@b");
}

/// A web server that wants a sign-in. Returns the heads of the requests it got.
fn guarded() -> (String, std::sync::mpsc::Receiver<String>) {
    use std::io::{BufRead, BufReader};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let mut head = String::new();
            let mut reader = BufReader::new(s.try_clone().unwrap());
            while reader.read_line(&mut head).is_ok_and(|n| n > 2) {}
            let _ = tx.send(head);
            let _ = s.write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    });
    (origin, rx)
}

#[test]
fn a_sign_in_goes_to_its_own_address_only() {
    let place = Place::new();
    let mut ann = place.pair();
    let (mine, asked) = guarded();
    let (strange, asked_elsewhere) = guarded();
    ann.sign_in = Some(SignIn { origin: mine.clone(), secret: "test-secret".into() });
    let heads = |rx: &std::sync::mpsc::Receiver<String>| rx.try_iter().collect::<Vec<_>>().join("\n").to_lowercase();
    ann.set_remote(&format!("{mine}/owner/name")).unwrap();
    let e = ann.push().unwrap_err();
    assert_eq!(e.kind, "sign-in", "{e:?}");
    // "x-access-token:test-secret" as base64.
    assert!(heads(&asked).contains("authorization: basic eC1hY2Nlc3MtdG9rZW46dGVzdC1zZWNyZXQ=".to_lowercase().as_str()));
    assert!(!e.message.contains("test-secret"));
    ann.set_remote(&format!("{strange}/owner/name")).unwrap();
    assert_eq!(ann.fetch().unwrap_err().kind, "sign-in");
    let seen = heads(&asked_elsewhere);
    assert!(seen.contains("get /owner/name") && !seen.contains("authorization"), "{seen}");
    // Nor is it kept anywhere in the repository.
    assert!(!std::fs::read_to_string(place.0.join("ann/.git/config")).unwrap().contains("test-secret"));
}

#[test]
fn a_repository_is_found_without_running_anything() {
    let place = Place::new();
    place.pair();
    std::fs::create_dir_all(place.0.join("ann/boards/a")).unwrap();
    std::fs::write(place.0.join("ann/boards/a/x.electura"), "{}").unwrap();
    assert_eq!(root_of(&place.0.join("ann/boards/a/x.electura")), Some(place.0.join("ann")));
    assert_eq!(projects_in(&place.0.join("ann")), ["board.electura", "boards/a/x.electura"]);
    assert!(Repo::open(place.git(), &place.0.join("ann"), &place.0.join("empty"), None).is_err());
    let below = Repo::open(place.git(), &place.0.join("ann"), &place.0.join("ann/boards/a/x.electura"), None).unwrap();
    below.set_author("a", "a@example.com").unwrap();
    below.commit(&project("x"), "Below", &|_| true).unwrap();
    assert_eq!((below.history(9, 0).unwrap().len(), below.file.as_str()), (1, "boards/a/x.electura"));
}

#[test]
fn versions_another_program_fetched_are_not_taken_back() {
    let place = Place::new();
    let ann = place.pair();
    let ben = place.clone("ben");
    ben.commit(&project("5k"), "From Ben", &|_| true).unwrap();
    ben.push().unwrap();
    place.by_hand("ann", &["pull", "--quiet", "--ff-only"]);
    // Ann's window still has the project from before, and knows that.
    let e = ann.commit(&project("2k"), "Mine", &|disk| disk == project("1k")).unwrap_err();
    assert_eq!((e.kind, ann.on_disk().unwrap()), ("found", project("5k")));
}

#[test]
fn a_copy_for_reading_follows_the_repository() {
    let place = Place::new();
    let ann = place.pair();
    let (git, hub, copy) = (place.git(), place.0.join("hub").to_string_lossy().into_owned(), place.0.join("deep/copy"));
    let read = || std::fs::read_to_string(copy.join("board.electura")).unwrap();
    Repo::follow(&git, &hub, &copy, None).unwrap();
    assert_eq!(read(), project("1k"));
    // Another history takes the place of this one too: nobody works in the copy.
    std::fs::write(copy.join("board.electura"), "changed by hand").unwrap();
    std::fs::write(ann.root.join("parts.csv"), "Number").unwrap();
    place.by_hand("ann", &["add", "parts.csv"]);
    place.by_hand("ann", &["commit", "--quiet", "--amend", "-m", "Other"]);
    place.by_hand("ann", &["push", "--quiet", "--force"]);
    Repo::follow(&git, &hub, &copy, None).unwrap();
    assert_eq!((read(), copy.join("parts.csv").exists()), (project("1k"), true));
    // Without the repository the copy stays as it was.
    std::fs::rename(place.0.join("hub"), place.0.join("away")).unwrap();
    assert!(Repo::follow(&git, &hub, &copy, None).is_err());
    assert!(copy.join("parts.csv").exists());
    assert!(Repo::follow(&git, &hub, &place.0.join("other"), None).is_err() && !place.0.join("other").exists());
}

#[cfg(unix)]
#[test]
fn a_link_in_a_repository_leads_nowhere_in_a_copy_for_reading() {
    let place = Place::new();
    let ann = place.pair();
    std::os::unix::fs::symlink("/etc/hosts", ann.root.join("parts.csv")).unwrap();
    place.by_hand("ann", &["add", "parts.csv"]);
    place.by_hand("ann", &["commit", "--quiet", "-m", "Link"]);
    place.by_hand("ann", &["push", "--quiet"]);
    let copy = place.0.join("copy");
    Repo::follow(&place.git(), &place.0.join("hub").to_string_lossy(), &copy, None).unwrap();
    assert!(!copy.join("parts.csv").is_symlink());
    assert_eq!(std::fs::read_to_string(copy.join("parts.csv")).unwrap(), "/etc/hosts");
}
