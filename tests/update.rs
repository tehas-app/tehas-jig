//! `update`: a repository moves to a newer version of a jig. Each test
//! makes a git repository with a small jig, `note`, at version 1 (one
//! generated file and one scaffold), commits it, copies version 2 in and
//! runs `update`.

mod common;

use std::path::Path;
use std::process::Command;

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

const SCHEMA: &str = r#"[fields.name]
type = "ident"
doc = "the note"

[fields.title]
type = "string"
doc = "its title"
"#;

/// Version 1's scaffold: a title, a body to fill, and a footer.
const NOTE_V1: &str = "# {{ title }}\n\nBody.\n\nOwner: someone.\n\n---\nFooter v1.\n";
/// Version 2 changes only the footer.
const NOTE_V2: &str = "# {{ title }}\n\nBody.\n\nOwner: someone.\n\n---\nFooter v2, with a link.\n";

fn write(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn jig(dir: &Path, version: &str, note: &str, gen_line: &str) {
    let j = dir.join(".tehas/jigs/note");
    write(&j.join("jig.toml"), &JIG_TOML.replace("VERSION", version));
    write(&j.join("spec.schema.toml"), SCHEMA);
    write(&j.join("templates/note.md.j2"), note);
    write(
        &j.join("templates/gen.j2"),
        &format!("{{{{ marker }}}}\n{gen_line} {{{{ title }}}}\n"),
    );
}

fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "git {args:?}: {}", err(&o));
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let o = run(dir, args);
    assert!(o.status.success(), "{args:?}: {}{}", out(&o), err(&o));
    out(&o)
}

/// A repository at version 1 with one note, `a`, committed.
fn at_v1() -> Fixture {
    let dir = scratch(None, &[]);
    write(
        &dir.join(".tehas/jigs/jigs.toml"),
        "[jigs.note]\nsource = \"own\"\n",
    );
    jig(&dir, "1", NOTE_V1, "index v1:");
    git(&dir, &["init", "-q"]);
    ok(
        &dir,
        &["new", "note", "--set", "name=a", "--set", "title=Alpha"],
    );
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "v1"]);
    dir
}

fn note(dir: &Path) -> String {
    read(&dir.join("notes/a.md"))
}

#[test]
fn an_edited_scaffold_takes_the_new_version_and_keeps_the_edit() {
    let dir = at_v1();
    let edited = note(&dir).replace("Body.", "What the author wrote.");
    write(&dir.join("notes/a.md"), &edited);
    jig(&dir, "2", NOTE_V2, "index v2:");
    let o = ok(&dir, &["update", "note"]);
    assert!(o.contains("notes/a.md (scaffold, merged)"), "{o}");
    let n = note(&dir);
    assert!(n.contains("What the author wrote."), "{n}");
    assert!(n.contains("Footer v2, with a link."), "{n}");
    assert!(read(&dir.join("notes/a.gen")).contains("index v2: Alpha"));
    let lock = read(&dir.join(".tehas/jigs/lock.toml"));
    assert!(
        lock.contains("version = \"2\"") && !lock.contains("version = \"1\""),
        "{lock}"
    );
    ok(&dir, &["check"]);
}

#[test]
fn an_unedited_scaffold_is_replaced_by_the_new_version() {
    let dir = at_v1();
    jig(&dir, "2", NOTE_V2, "index v1:");
    let o = ok(&dir, &["update", "note"]);
    assert!(o.contains("not edited"), "{o}");
    assert_eq!(
        note(&dir),
        "# Alpha\n\nBody.\n\nOwner: someone.\n\n---\nFooter v2, with a link.\n"
    );
    ok(&dir, &["check"]);
}

#[test]
fn a_conflict_is_left_for_a_person_and_check_refuses_it() {
    let dir = at_v1();
    let edited = note(&dir).replace("Footer v1.", "Footer the author's.");
    write(&dir.join("notes/a.md"), &edited);
    jig(&dir, "2", NOTE_V2, "index v1:");
    let o = run(&dir, &["update", "note"]);
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    assert!(err(&o).contains("notes/a.md: 1 conflicts"), "{}", err(&o));
    let n = note(&dir);
    assert!(
        n.contains("<<<<<<< notes/a.md")
            && n.contains("||||||| jig note 1")
            && n.contains(">>>>>>> jig note 2"),
        "{n}"
    );
    let c = run(&dir, &["check"]);
    assert_eq!(c.status.code(), Some(1));
    assert!(err(&c).contains("unresolved merge"), "{}", err(&c));
    let resolved =
        "# Alpha\n\nBody.\n\nOwner: someone.\n\n---\nFooter the author's, with a link.\n";
    write(&dir.join("notes/a.md"), resolved);
    ok(&dir, &["check"]);
}

#[test]
fn the_same_version_in_head_has_nothing_to_update() {
    let dir = at_v1();
    let o = ok(&dir, &["update", "note"]);
    assert!(o.contains("nothing to update"), "{o}");
}

#[test]
fn a_jig_changed_without_a_new_version_is_refused() {
    let dir = at_v1();
    jig(&dir, "1", NOTE_V2, "index v1:");
    let o = run(&dir, &["update", "note"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("without a new version"), "{}", err(&o));
}

#[test]
fn the_wrong_old_version_writes_nothing() {
    let dir = at_v1();
    let before = note(&dir);
    jig(&dir, "3", NOTE_V2, "index v3:");
    // An "old" version that never wrote this note.
    let wrong = dir.join("wrong");
    jig(
        &wrong,
        "2",
        "# {{ title }}\n\nSomething else.\n",
        "index v2:",
    );
    let o = run(
        &dir,
        &[
            "update",
            "note",
            "--from",
            wrong.join(".tehas/jigs/note").to_str().unwrap(),
        ],
    );
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    assert!(err(&o).contains("nothing written"), "{}", err(&o));
    assert_eq!(note(&dir), before);
    assert!(read(&dir.join("notes/a.gen")).contains("index v1:"));
}

#[test]
fn a_jig_not_in_head_says_how_to_go_on() {
    let dir = scratch(None, &[]);
    write(
        &dir.join(".tehas/jigs/jigs.toml"),
        "[jigs.note]\nsource = \"own\"\n",
    );
    jig(&dir, "1", NOTE_V1, "index v1:");
    git(&dir, &["init", "-q"]);
    let o = run(&dir, &["update", "note"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("--from"), "{}", err(&o));
}

/// Version 1 with a second note, `b`, whose spec is then removed.
fn with_an_orphan() -> Fixture {
    let dir = at_v1();
    ok(
        &dir,
        &["new", "note", "--set", "name=b", "--set", "title=Beta"],
    );
    std::fs::remove_file(dir.join(".tehas/jigs/specs/note/b.toml")).unwrap();
    dir
}

#[test]
fn an_output_whose_spec_is_gone_goes_only_when_nobody_edited_it() {
    let dir = with_an_orphan();
    let made = read(&dir.join("notes/b.gen"));
    let edited = format!("{made}a line by hand\n");
    write(&dir.join("notes/b.gen"), &edited);
    let o = run(&dir, &["apply"]);
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    assert!(err(&o).contains("edited by hand"), "{}", err(&o));
    assert_eq!(read(&dir.join("notes/b.gen")), edited);

    write(&dir.join("notes/b.gen"), &made);
    ok(&dir, &["apply"]);
    assert!(!dir.join("notes/b.gen").exists());
}

#[test]
fn update_writes_nothing_when_apply_would_refuse() {
    let dir = with_an_orphan();
    write(&dir.join("notes/b.gen"), "by hand\n");
    let before = note(&dir);
    jig(&dir, "2", NOTE_V2, "index v2:");
    let o = run(&dir, &["update", "note"]);
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    assert!(
        err(&o).contains("update: nothing written") && err(&o).contains("notes/b.gen"),
        "{}",
        err(&o)
    );
    assert_eq!(note(&dir), before);
    assert!(!read(&dir.join("notes/a.gen")).contains("index v2:"));
}
