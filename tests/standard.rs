//! Jigs from tehas-standard (std5 repository.md §10), served the way the
//! standard serves its check libraries: a follower reads the line's latest
//! stamp through the cache, a frozen repository its vendored, pinned copy.
//! Each test builds a small standard as a local git repository, with date
//! tags and the head tag `std5`, and points `TEHAS_STANDARD_FROM` at it.

mod common;

use std::path::Path;
use std::process::{Command, Output};

use common::*;

const JIG_TOML: &str = r##"name = "note"
version = "VERSION"
use = "a note and its index line"
key = "name"

[[output]]
kind = "generated"
path = "notes/{{ name }}.gen"
template = "gen.j2"
comment = "#"

[[output]]
kind = "scaffold"
path = "notes/{{ name }}.md"
template = "note.md.j2"
"##;

const SCHEMA: &str = "[fields.name]\ntype = \"ident\"\ndoc = \"the note\"\n";
const NOTE_V1: &str = "# {{ name }}\n\nBody.\n\n---\nFooter v1.\n";
const NOTE_V2: &str = "# {{ name }}\n\nBody.\n\n---\nFooter v2.\n";

fn put(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "git {args:?}: {}", err(&o));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// A standard whose line std5 has the jig `note` at `version`, stamped
/// `stamp`; the head tag `std5` moves to it.
fn stamp(std: &Path, stamp: &str, version: &str, note: &str, program: &str) {
    let j = std.join("std5/jigs/note");
    put(&j.join("jig.toml"), &JIG_TOML.replace("VERSION", version));
    put(&j.join("spec.schema.toml"), SCHEMA);
    put(&j.join("templates/note.md.j2"), note);
    put(
        &j.join("templates/gen.j2"),
        &format!("{{{{ marker }}}}\nindex v{version}: {{{{ name }}}}\n"),
    );
    put(
        &std.join("std5/jigs/program.toml"),
        &format!("version = \"{program}\"\n"),
    );
    git(std, &["add", "-A"]);
    git(std, &["commit", "-qm", stamp]);
    git(
        std,
        &[
            "tag",
            "-a",
            stamp,
            "-m",
            &format!("tehas-standard std5 at {stamp}"),
        ],
    );
    git(
        std,
        &[
            "tag",
            "-f",
            "-a",
            "std5",
            "-m",
            &format!("tehas-standard std5 head at {stamp}"),
        ],
    );
}

struct World {
    _dir: Fixture,
    std: std::path::PathBuf,
    repo: std::path::PathBuf,
    cache: std::path::PathBuf,
}

/// A standard at one stamp with note 1, and a repository that follows std5
/// (or is frozen at the stamp, with `stamp`) and lists note from it.
fn world(frozen: bool) -> World {
    let dir = scratch(None, &[]);
    let std = dir.join("standard");
    std::fs::create_dir_all(&std).unwrap();
    git(&std, &["init", "-q"]);
    stamp(&std, "2026-12-20", "1", NOTE_V1, "0.1.0");
    let repo = dir.join("repo");
    let pointer = if frozen {
        "[standard]\nurl = \"https://github.com/tehas-app/tehas-standard\"\nversion = \"std5\"\nstamp = \"2026-12-20\"\n"
    } else {
        "[standard]\nurl = \"https://github.com/tehas-app/tehas-standard\"\nversion = \"std5\"\n"
    };
    put(&repo.join(".tehas/tehas.toml"), pointer);
    put(
        &repo.join(".tehas/jigs/jigs.toml"),
        "[jigs.note]\nsource = \"std5\"\n",
    );
    git(&repo, &["init", "-q"]);
    let cache = dir.join("cache");
    World {
        std,
        repo,
        cache,
        _dir: dir,
    }
}

impl World {
    fn run(&self, args: &[&str]) -> Output {
        self.run_from(self.std.to_str().unwrap(), args)
    }

    fn run_from(&self, from: &str, args: &[&str]) -> Output {
        Command::new(BIN)
            .args(["--root", self.repo.to_str().unwrap()])
            .args(args)
            .env("TEHAS_STANDARD_FROM", from)
            .env("XDG_CACHE_HOME", &self.cache)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert!(o.status.success(), "{args:?}: {}{}", out(&o), err(&o));
        out(&o)
    }

    fn fails(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert_eq!(o.status.code(), Some(1), "{args:?}: {}", out(&o));
        err(&o)
    }

    /// Vendor the jig and program.toml as dot_tehas.py sync does, and pin
    /// each file in the pointer.
    fn vendor(&self) {
        let mut pins = String::from("\n[sha256]\n");
        let src = self.std.join("std5/jigs");
        let mut files = vec!["program.toml".to_string()];
        for f in [
            "note/jig.toml",
            "note/spec.schema.toml",
            "note/templates/note.md.j2",
            "note/templates/gen.j2",
        ] {
            files.push(f.to_string());
        }
        files.sort();
        for f in files {
            let data = std::fs::read(src.join(&f)).unwrap();
            put(
                &self.repo.join(".tehas/jigs").join(&f),
                std::str::from_utf8(&data).unwrap(),
            );
            pins.push_str(&format!("\".tehas/jigs/{f}\" = \"{}\"\n", sha(&data)));
        }
        let p = self.repo.join(".tehas/tehas.toml");
        put(&p, &(read(&p) + &pins));
    }
}

fn sha(b: &[u8]) -> String {
    let o = Command::new("sha256sum")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut c| {
            use std::io::Write;
            c.stdin.take().unwrap().write_all(b)?;
            c.wait_with_output()
        })
        .unwrap();
    String::from_utf8_lossy(&o.stdout)[..64].to_string()
}

#[test]
fn a_follower_reads_the_standards_jig_from_the_lines_head() {
    let w = world(false);
    assert!(w.ok(&["list"]).contains("note 1 (std5)"));
    w.ok(&["new", "note", "--set", "name=a"]);
    assert!(read(&w.repo.join("notes/a.gen")).contains("index v1: a"));
    w.ok(&["check"]);
    assert!(
        !w.repo.join(".tehas/jigs/note").exists(),
        "a follower keeps no copy"
    );
}

#[test]
fn a_new_stamp_reaches_a_follower_and_update_merges_its_scaffolds() {
    let w = world(false);
    w.ok(&["new", "note", "--set", "name=a"]);
    let edited = read(&w.repo.join("notes/a.md")).replace("Body.", "The author's.");
    put(&w.repo.join("notes/a.md"), &edited);
    stamp(&w.std, "2026-12-21", "2", NOTE_V2, "0.1.0");
    let e = w.fails(&["check"]);
    assert!(e.contains("notes/a.gen: stale"), "{e}");
    let o = w.ok(&["update", "note"]);
    assert!(o.contains("notes/a.md (scaffold, merged)"), "{o}");
    let n = read(&w.repo.join("notes/a.md"));
    assert!(
        n.contains("The author's.") && n.contains("Footer v2."),
        "{n}"
    );
    assert!(read(&w.repo.join("notes/a.gen")).contains("index v2: a"));
    w.ok(&["check"]);
}

#[test]
fn a_follower_runs_offline_at_the_cached_head_and_says_so() {
    let w = world(false);
    w.ok(&["list"]);
    let away = w.std.with_file_name("standard-away");
    std::fs::rename(&w.std, &away).unwrap();
    let o = w.run(&["list"]);
    std::fs::rename(&away, &w.std).unwrap();
    assert!(o.status.success(), "{}", err(&o));
    assert!(err(&o).contains("could not be reached"), "{}", err(&o));
}

#[test]
fn a_follower_with_nothing_cached_and_no_network_stops() {
    let w = world(false);
    let o = w.run_from("/nonexistent/standard", &["list"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("nothing is cached"), "{}", err(&o));
}

#[test]
fn a_follower_keeps_no_copy_of_the_standards_jig() {
    let w = world(false);
    put(
        &w.repo.join(".tehas/jigs/note/jig.toml"),
        "name = \"note\"\n",
    );
    let e = w.fails(&["list"]);
    assert!(e.contains("keeps no copy"), "{e}");
}

#[test]
fn a_frozen_repository_runs_its_pinned_copy_and_refuses_an_edit() {
    let w = world(true);
    w.vendor();
    w.ok(&["new", "note", "--set", "name=a"]);
    w.ok(&["check"]);
    let t = w.repo.join(".tehas/jigs/note/templates/gen.j2");
    put(&t, &(read(&t) + "extra\n"));
    let e = w.fails(&["check"]);
    assert!(e.contains("gen.j2: edited"), "{e}");
}

#[test]
fn a_frozen_repository_without_its_pins_is_refused() {
    let w = world(true);
    let e = w.fails(&["list"]);
    assert!(e.contains("program.toml"), "{e}");
}

#[test]
fn an_older_program_than_the_stamp_names_is_refused() {
    let w = world(false);
    stamp(&w.std, "2026-12-21", "1", NOTE_V1, "99.0.0");
    let e = w.fails(&["list"]);
    assert!(
        e.contains("need tehas-jig 99.0.0") && e.contains("--tag v99.0.0"),
        "{e}"
    );
}

#[test]
fn a_source_other_than_the_line_followed_is_refused() {
    let w = world(false);
    put(
        &w.repo.join(".tehas/jigs/jigs.toml"),
        "[jigs.note]\nsource = \"std4\"\n",
    );
    let e = w.fails(&["list"]);
    assert!(e.contains("source = \"std4\""), "{e}");
}
