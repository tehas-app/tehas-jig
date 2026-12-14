//! Jigs from tehas-standard, the way the standard serves its check libraries
//! (std5 repository.md §1.3, §1.4, §10).
//!
//! A jig listed with `source = "<line>"` (such as `"std5"`) is the line's
//! own, `<line>/jigs/<name>/` in the standard, and the line must be the one
//! `.tehas/tehas.toml` follows:
//!
//! - **A follower** (`[standard] version = "std5"`, no `stamp`) vendors
//!   nothing: each run reads the jig at the line's latest stamp, through
//!   the cache the architecture script keeps (one bare repository per
//!   source under `$XDG_CACHE_HOME/tehas-standard/`, the head tag fetched
//!   into `refs/tehas/<line>`). With no network it runs at the cached head
//!   and says so; with nothing cached it stops.
//! - **A frozen repository** (`stamp = "<date tag>"`) vendors the jig byte
//!   for byte into `.tehas/jigs/<name>/`, each file pinned in the pointer's
//!   `[sha256]` by the standard's `tools/dot_tehas.py sync`. An edited or
//!   unpinned file is refused: a repository changes a shared shape with a
//!   jig of its own, never by editing the standard's.
//!
//! Either way the stamp names the tehas-jig its jigs need, in
//! `<line>/jigs/program.toml` (`version = "x.y.z"`), and an older program
//! refuses to run them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util::{read_opt, sha256, walk, write};
use crate::{Fail, fail};

pub const POINTER: &str = ".tehas/tehas.toml";
pub const PROGRAM: &str = "program.toml";
const STANDARD_URL: &str = "https://github.com/tehas-app/tehas-standard";
const FROM_ENV: &str = "TEHAS_STANDARD_FROM";

/// What `.tehas/tehas.toml` (or a root `tehas.toml`) says of the standard.
pub struct Pointer {
    pub url: String,
    pub version: String,
    pub stamp: Option<String>,
    pub sha256: BTreeMap<String, String>,
}

pub fn pointer(root: &Path) -> Result<Option<Pointer>, Fail> {
    for p in [POINTER, "tehas.toml"] {
        let Some(text) = read_opt(&root.join(p))? else {
            continue;
        };
        let doc: toml::Table = toml::from_str(&text).map_err(|e| fail(format!("{p}: {e}")))?;
        let std = doc.get("standard").and_then(|v| v.as_table());
        let get = |k: &str| {
            std.and_then(|t| t.get(k))
                .and_then(|v| v.as_str())
                .map(String::from)
        };
        let sha256 = doc
            .get("sha256")
            .and_then(|v| v.as_table())
            .map(|t| {
                t.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        return Ok(Some(Pointer {
            url: get("url").unwrap_or_else(|| STANDARD_URL.to_string()),
            version: get("version").unwrap_or_default(),
            stamp: get("stamp"),
            sha256,
        }));
    }
    Ok(None)
}

/// A scratch folder, removed when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(what: &str) -> Result<Scratch, Fail> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let dir =
            std::env::temp_dir().join(format!("tehas-jig-{what}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| fail(format!("{}: {e}", dir.display())))?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn quiet_git(cwd: &Path, args: &[&str]) -> Result<(bool, Vec<u8>), Fail> {
    let o = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| fail(format!("git: {e}; jigs from the standard need git")))?;
    Ok((o.status.success(), o.stdout))
}

fn text(b: Vec<u8>) -> String {
    String::from_utf8_lossy(&b).trim().to_string()
}

/// The cache the architecture script keeps, so both read one resolution.
fn cache_dir(source: &str) -> PathBuf {
    let home = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        });
    home.join("tehas-standard")
        .join(&sha256(source.as_bytes())[..16])
}

/// tehas-standard at one tag: the line's head, or a date tag.
pub struct At {
    repo: PathBuf,
    pub commit: String,
    pub stamp: String,
    pub notes: Vec<String>,
}

pub fn source(p: &Pointer) -> String {
    std::env::var(FROM_ENV).unwrap_or_else(|_| p.url.clone())
}

fn bare(source: &str) -> Result<PathBuf, Fail> {
    let repo = cache_dir(source);
    if !repo.is_dir() {
        std::fs::create_dir_all(&repo).map_err(|e| fail(format!("{}: {e}", repo.display())))?;
        quiet_git(&repo, &["init", "--quiet", "--bare"])?;
    }
    Ok(repo)
}

impl At {
    /// The line's latest stamp: the head tag `<line>`, whose subject reads
    /// "tehas-standard <line> head at <stamp>".
    pub fn head(source: &str, line: &str) -> Result<At, Fail> {
        let repo = bare(source)?;
        let r = format!("refs/tehas/{line}");
        let mut notes = Vec::new();
        let fetched = quiet_git(
            &repo,
            &[
                "fetch",
                "--quiet",
                "--depth=1",
                "--no-tags",
                source,
                &format!("+refs/tags/{line}:{r}"),
            ],
        )?
        .0;
        if !fetched {
            if !quiet_git(
                &repo,
                &[
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    &format!("{r}^{{commit}}"),
                ],
            )?
            .0
            {
                return Err(fail(format!(
                    "{line}: cannot read the line's head from {source}, and nothing is cached at {}; a follower needs the network once, or freeze the repository with a stamp and vendored jigs (dot_tehas.py sync)",
                    repo.display()
                )));
            }
            notes.push(format!(
                "warning: {source} could not be reached; the jigs are the last resolution of {line}, cached at {}",
                repo.display()
            ));
        }
        if text(quiet_git(&repo, &["cat-file", "-t", &r])?.1) != "tag" {
            return Err(fail(format!(
                "{line}: the head is not an annotated tag in {source}"
            )));
        }
        let subject =
            text(quiet_git(&repo, &["for-each-ref", "--format=%(contents:subject)", &r])?.1);
        let want = format!("tehas-standard {line} head at ");
        let Some(stamp) = subject.strip_prefix(&want).map(str::to_string) else {
            return Err(fail(format!(
                "{line}: the head's subject reads {subject:?}, not \"{want}<stamp>\""
            )));
        };
        let commit = text(quiet_git(&repo, &["rev-parse", &format!("{r}^{{commit}}")])?.1);
        Ok(At {
            repo,
            commit,
            stamp,
            notes,
        })
    }

    /// One date tag, for `update` to find the stamp that wrote a file.
    pub fn tag(source: &str, tag: &str) -> Result<Option<At>, Fail> {
        let repo = bare(source)?;
        let r = format!("refs/tehas/stamp/{tag}");
        if !quiet_git(
            &repo,
            &[
                "fetch",
                "--quiet",
                "--depth=1",
                "--no-tags",
                source,
                &format!("+refs/tags/{tag}:{r}"),
            ],
        )?
        .0
        {
            return Ok(None);
        }
        let commit = text(quiet_git(&repo, &["rev-parse", &format!("{r}^{{commit}}")])?.1);
        Ok(Some(At {
            repo,
            commit,
            stamp: tag.to_string(),
            notes: Vec::new(),
        }))
    }

    pub fn show(&self, path: &str) -> Result<Option<Vec<u8>>, Fail> {
        let (ok, out) = quiet_git(&self.repo, &["show", &format!("{}:{path}", self.commit)])?;
        Ok(ok.then_some(out))
    }

    /// Copies the folder `dir` of the standard into `into`; false when the
    /// standard has no such folder.
    pub fn extract(&self, dir: &str, into: &Path) -> Result<bool, Fail> {
        let (ok, out) = quiet_git(
            &self.repo,
            &[
                "ls-tree",
                "-r",
                "--name-only",
                &self.commit,
                "--",
                &format!("{dir}/"),
            ],
        )?;
        let files = text(out);
        if !ok || files.is_empty() {
            return Ok(false);
        }
        for f in files.lines() {
            let Some(inside) = f.strip_prefix(&format!("{dir}/")) else {
                continue;
            };
            let data = self
                .show(f)?
                .ok_or_else(|| fail(format!("{f}: unreadable at {}", self.stamp)))?;
            let t = String::from_utf8(data).map_err(|_| fail(format!("{f}: not UTF-8")))?;
            write(&into.join(inside), &t)?;
        }
        Ok(true)
    }
}

/// The date tags of the standard, newest first: `git ls-remote`, no fetch.
pub fn date_tags(source: &str) -> Result<Vec<String>, Fail> {
    let o = Command::new("git")
        .args(["ls-remote", "--tags", source])
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| fail(format!("git: {e}")))?;
    let mut tags: Vec<String> = String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter_map(|l| {
            l.split_once("refs/tags/")
                .map(|(_, t)| t.trim_end_matches("^{}").to_string())
        })
        .filter(|t| {
            let b = t.as_bytes();
            b.len() >= 10
                && b[..10].iter().enumerate().all(|(i, c)| {
                    if i == 4 || i == 7 {
                        *c == b'-'
                    } else {
                        c.is_ascii_digit()
                    }
                })
        })
        .collect();
    tags.sort_by_key(|t| {
        let (d, n) = t.split_once('.').unwrap_or((t, "1"));
        (d.to_string(), n.parse::<u32>().unwrap_or(1))
    });
    tags.dedup();
    tags.reverse();
    Ok(tags)
}

fn version_tuple(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// Refuses when this program is older than the one the stamp names.
pub fn check_program(text: Option<&str>, where_: &str) -> Result<(), Fail> {
    let Some(text) = text else {
        return Err(fail(format!(
            "{where_}: missing; the standard names the tehas-jig its jigs need there"
        )));
    };
    let doc: toml::Table = toml::from_str(text).map_err(|e| fail(format!("{where_}: {e}")))?;
    let need = doc.get("version").and_then(|v| v.as_str()).unwrap_or("");
    let have = env!("CARGO_PKG_VERSION");
    if version_tuple(have) < version_tuple(need) {
        return Err(fail(format!(
            "{where_}: the standard's jigs need tehas-jig {need}, and this is {have}; install it with cargo install --locked --git https://github.com/tehas-app/tehas-jig --tag v{need} tehas-jig"
        )));
    }
    Ok(())
}

/// Every file of a frozen repository's vendored copy is pinned and keeps
/// its pin; every pin under it has its file.
pub fn check_pins(root: &Path, dir: &str, pins: &BTreeMap<String, String>) -> Result<(), Fail> {
    let mut problems = Vec::new();
    let files: Vec<String> = if root.join(dir).is_dir() {
        walk(&root.join(dir))?
            .into_iter()
            .map(|f| format!("{dir}/{f}"))
            .collect()
    } else {
        Vec::new()
    };
    for f in &files {
        let bytes = std::fs::read(root.join(f)).map_err(|e| fail(format!("{f}: {e}")))?;
        match pins.get(f) {
            None => problems.push(format!(
                "{f}: in the standard's jig and not pinned in {POINTER}; vendor it with dot_tehas.py sync"
            )),
            Some(h) if *h != sha256(&bytes) => problems.push(format!(
                "{f}: edited: the standard's jig is never edited; add a jig of your own for another shape, or sync it again"
            )),
            Some(_) => {}
        }
    }
    for p in pins.keys().filter(|p| p.starts_with(&format!("{dir}/"))) {
        if !files.contains(p) {
            problems.push(format!(
                "{p}: pinned in {POINTER} and missing; run dot_tehas.py sync"
            ));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(fail(problems.join("\n")))
    }
}
