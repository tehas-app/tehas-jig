//! Shared by the end-to-end tests: scratch copies of fixtures with jigs in
//! them, and the built program.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

pub const BIN: &str = env!("CARGO_BIN_EXE_tehas-jig");
pub const ROOT: &str = env!("CARGO_MANIFEST_DIR");

static N: AtomicUsize = AtomicUsize::new(0);

pub fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dst = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dst);
        } else {
            std::fs::copy(e.path(), dst).unwrap();
        }
    }
}

/// A scratch folder, removed when the test ends.
pub struct Fixture(pub PathBuf);

impl std::ops::Deref for Fixture {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A scratch copy of `fixtures/<name>` (or an empty folder for `None`) with
/// each named jig of `jigs/` in its `.tehas/jigs/`.
pub fn scratch(name: Option<&str>, jigs: &[&str]) -> Fixture {
    let dir = std::env::temp_dir().join(format!(
        "tehas-jig-test-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    if let Some(n) = name {
        copy_dir(&Path::new(ROOT).join("fixtures").join(n), &dir);
    }
    for j in jigs {
        copy_dir(
            &Path::new(ROOT).join("jigs").join(j),
            &dir.join(".tehas/jigs").join(j),
        );
    }
    Fixture(dir)
}

/// An empty repository whose jigs.toml lists the named jigs, each with its
/// specs in `.tehas/jigs/specs/<jig>`.
pub fn empty_with(jigs: &[&str]) -> Fixture {
    let f = scratch(None, jigs);
    let mut t = String::new();
    for j in jigs {
        t.push_str(&format!(
            "[jigs.{j}]\nsource = \"own\"\nspecs = \".tehas/jigs/specs/{j}\"\n\n"
        ));
    }
    std::fs::write(f.join(".tehas/jigs/jigs.toml"), t).unwrap();
    f
}

pub fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .args(["--root", dir.to_str().unwrap()])
        .args(args)
        .output()
        .unwrap()
}

pub fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

pub fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

pub fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap()
}
