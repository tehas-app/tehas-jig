//! `update <jig>`: move a repository to a newer version of one jig. The
//! generated files and regions follow by `apply`; a scaffold is the
//! author's, so its change is merged in: the old version's render of its
//! spec is the base, the file as it is now is ours, the new version's
//! render is theirs (`git merge-file`). A conflict is left in the file as
//! `<<<<<<<` blocks, which `check` refuses until a person resolves them.
//!
//! The old version is the jig folder as committed at git HEAD, so the
//! steps are: copy the new version into `.tehas/jigs/<jig>/`, run
//! `update`, review and commit. `--from <dir>` names the old version's
//! folder instead.

use std::path::Path;
use std::process::Command;

use crate::lock::Lock;
use crate::ops::{apply, apply_refusals, spec_values};
use crate::render::render;
use crate::repo::{JIGS_DIR, Jig, Kind, Repo};
use crate::standard::{At, Scratch, date_tags, pointer, source};
use crate::util::{read, read_opt, sha256, write};
use crate::{Fail, fail};

fn git(root: &Path, args: &[&str]) -> Result<std::process::Output, Fail> {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|e| fail(format!("git: {e}; update needs git")))
}

/// The jig folder as committed at HEAD, copied into `into`.
fn from_head(repo: &Repo, name: &str, into: &Path) -> Result<(), Fail> {
    let dir = format!("{JIGS_DIR}/{name}");
    let ls = git(
        &repo.root,
        &[
            "ls-tree",
            "-r",
            "--name-only",
            "HEAD",
            "--",
            &format!("./{dir}"),
        ],
    )?;
    if !ls.status.success() {
        return Err(fail(format!(
            "update: git ls-tree HEAD failed: {}; give the old version's folder with --from",
            String::from_utf8_lossy(&ls.stderr).trim()
        )));
    }
    let files = String::from_utf8_lossy(&ls.stdout).to_string();
    if files.trim().is_empty() {
        return Err(fail(format!(
            "update: {dir} is not in git HEAD, so there is no old version to merge from; commit the jig as it was, or give --from"
        )));
    }
    // ls-tree prints paths from the top of the work tree; take ours apart
    // by the jig folder's name, which is the same in both.
    let top = git(&repo.root, &["rev-parse", "--show-prefix"])?;
    let prefix = String::from_utf8_lossy(&top.stdout).trim().to_string();
    for f in files.lines() {
        let rel = f.strip_prefix(&prefix).unwrap_or(f);
        let Some(inside) = rel.strip_prefix(&format!("{dir}/")) else {
            continue;
        };
        let show = git(&repo.root, &["show", &format!("HEAD:./{rel}")])?;
        if !show.status.success() {
            return Err(fail(format!(
                "update: git show HEAD:{rel} failed: {}",
                String::from_utf8_lossy(&show.stderr).trim()
            )));
        }
        let text = String::from_utf8(show.stdout)
            .map_err(|_| fail(format!("update: HEAD:{rel} is not UTF-8")))?;
        write(&into.join(inside), &text)?;
    }
    Ok(())
}

/// For a follower of the standard, which keeps no copy: the newest date
/// tag whose jig has the version the lock records, copied into `into`.
fn stamp_that_wrote(repo: &Repo, name: &str, into: &Path) -> Result<Option<String>, Fail> {
    let lock = Lock::read(repo)?;
    let Some(version) = lock
        .outputs
        .iter()
        .find(|e| e.jig == name)
        .map(|e| e.version.clone())
    else {
        return Ok(None);
    };
    let p = pointer(&repo.root)?.ok_or_else(|| fail("update: no pointer"))?;
    let src = source(&p);
    let dir = format!("{}/jigs/{name}", p.version);
    for tag in date_tags(&src)? {
        let Some(at) = At::tag(&src, &tag)? else {
            continue;
        };
        let Some(jt) = at.show(&format!("{dir}/jig.toml"))? else {
            continue;
        };
        let jt: toml::Table = toml::from_str(&String::from_utf8_lossy(&jt))
            .map_err(|e| fail(format!("tehas-standard {tag}:{dir}/jig.toml: {e}")))?;
        if jt.get("version").and_then(|v| v.as_str()) == Some(version.as_str()) {
            at.extract(&dir, into)?;
            return Ok(Some(format!("tehas-standard {tag}:{dir}")));
        }
    }
    Err(fail(format!(
        "update: no stamp of {} has jig {name} at version {version}, which the lock records; give the old version with --from",
        p.version
    )))
}

fn same(a: &Jig, b: &Jig) -> bool {
    a.version == b.version
        && a.templates == b.templates
        && a.outputs.len() == b.outputs.len()
        && a.outputs
            .iter()
            .zip(&b.outputs)
            .all(|(x, y)| (x.kind, &x.path, &x.template) == (y.kind, &y.path, &y.template))
}

/// One scaffold's merge, decided before anything is written.
enum Step {
    /// The new version writes the same for this spec.
    Same,
    /// Nobody edited it: the new version's render replaces it.
    Replace(String),
    /// Edited and changed: the merge, and how many conflicts it left.
    Merge(String, usize),
}

/// `git merge-file -p --diff3`: the merged text and its count of conflicts.
fn merge(
    path: &str,
    ours: &str,
    base: &str,
    theirs: &str,
    old: &str,
    new: &str,
) -> Result<(String, usize), Fail> {
    let s = Scratch::new("merge")?;
    let (o, b, t) = (s.0.join("ours"), s.0.join("base"), s.0.join("theirs"));
    write(&o, ours)?;
    write(&b, base)?;
    write(&t, theirs)?;
    let out = Command::new("git")
        .args([
            "merge-file",
            "-p",
            "--diff3",
            "-L",
            path,
            "-L",
            old,
            "-L",
            new,
        ])
        .arg(&o)
        .arg(&b)
        .arg(&t)
        .output()
        .map_err(|e| fail(format!("git merge-file: {e}; update needs git")))?;
    let code = out.status.code().unwrap_or(-1);
    if code < 0 {
        return Err(fail(format!(
            "{path}: git merge-file failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    let text = String::from_utf8(out.stdout)
        .map_err(|_| fail(format!("{path}: the merge is not UTF-8")))?;
    Ok((text, code as usize))
}

pub fn update(repo: &Repo, name: &str, from: Option<&str>) -> Result<(), Fail> {
    let new = repo.jig(name)?;
    let scratch;
    let (base, label) = match from {
        Some(d) => {
            let p = Path::new(d);
            let p = if p.is_absolute() {
                p.to_path_buf()
            } else {
                std::env::current_dir()
                    .map_err(|e| fail(format!("current folder: {e}")))?
                    .join(p)
            };
            (p, d.to_string())
        }
        None if repo.line.is_some() => {
            scratch = Scratch::new("old")?;
            match stamp_that_wrote(repo, name, &scratch.0)? {
                Some(label) => (scratch.0.clone(), label),
                None => {
                    println!("update: nothing of jig {name} is in the lock yet: nothing to merge");
                    return apply(repo);
                }
            }
        }
        None => {
            scratch = Scratch::new("old")?;
            from_head(repo, name, &scratch.0)?;
            (scratch.0.clone(), format!("HEAD:{JIGS_DIR}/{name}"))
        }
    };
    let old = Repo::jig_in(name, &base, &label, &new.entry)?;
    if same(&old, &new) {
        println!(
            "update: jig {name} is version {} in {label} too: nothing to update",
            new.version
        );
        return Ok(());
    }
    if old.version == new.version {
        return Err(fail(format!(
            "update: jig {name} changed without a new version (both are {}); give the new one its own version in jig.toml",
            new.version
        )));
    }
    let refused = apply_refusals(repo)?;
    if !refused.is_empty() {
        return Err(fail(format!(
            "update: nothing written; apply would refuse:\n{}",
            refused.join("\n")
        )));
    }
    let lock = Lock::read(repo)?;
    let (from_v, to_v) = (
        format!("jig {name} {}", old.version),
        format!("jig {name} {}", new.version),
    );
    let mut steps: Vec<(String, Step)> = Vec::new();
    let mut problems = Vec::new();
    for spec in repo.specs(&new)? {
        let text = read(&repo.path(&spec))?;
        let (nv, ov) = (
            spec_values(&new, &spec, &text),
            spec_values(&old, &spec, &text),
        );
        let (nv, ov) = match (nv, ov) {
            (Ok(n), Ok(o)) => (n, o),
            (Err(e), _) => {
                problems.extend(e);
                continue;
            }
            (_, Err(e)) => {
                problems.extend(e.into_iter().map(|m| format!("{m} (read with {label})")));
                continue;
            }
        };
        let theirs_all = render(&new, &spec, &nv)?;
        let base_all = render(&old, &spec, &ov)?;
        for t in theirs_all.iter().filter(|r| r.kind == Kind::Scaffold) {
            let Some(b) = base_all
                .iter()
                .find(|r| r.kind == Kind::Scaffold && r.path == t.path)
            else {
                continue;
            };
            let Some(cur) = read_opt(&repo.path(&t.path))? else {
                continue;
            };
            if let Some(e) = lock.get(&t.path, None)
                && (e.version != old.version || e.sha256 != sha256(b.content.as_bytes()))
            {
                problems.push(format!(
                    "{}: the lock says jig {name} {} wrote it, and {label} (version {}) renders it otherwise; give --from the version that wrote it (or, if apply already ran on the new version, restore .tehas/jigs/lock.toml from git first)",
                    t.path, e.version, old.version
                ));
                continue;
            }
            let step = if t.content == b.content {
                Step::Same
            } else if cur == b.content {
                Step::Replace(t.content.clone())
            } else {
                let (text, n) = merge(&t.path, &cur, &b.content, &t.content, &from_v, &to_v)?;
                Step::Merge(text, n)
            };
            steps.push((t.path.clone(), step));
        }
    }
    if !problems.is_empty() {
        return Err(fail(format!(
            "update: nothing written:\n{}",
            problems.join("\n")
        )));
    }
    let mut conflicts = Vec::new();
    for (path, step) in &steps {
        match step {
            Step::Same => {}
            Step::Replace(text) => {
                write(&repo.path(path), text)?;
                println!("wrote {path} (scaffold, not edited: the new version's)");
            }
            Step::Merge(text, 0) => {
                write(&repo.path(path), text)?;
                println!("wrote {path} (scaffold, merged)");
            }
            Step::Merge(text, n) => {
                write(&repo.path(path), text)?;
                println!("wrote {path} (scaffold, merged with {n} conflicts)");
                conflicts.push(format!("{path}: {n} conflicts"));
            }
        }
    }
    apply(repo)?;
    println!("update: jig {name} {} to {}", old.version, new.version);
    if conflicts.is_empty() {
        Ok(())
    } else {
        Err(fail(format!(
            "update: resolve the <<<<<<< blocks, then run tehas-jig check:\n{}",
            conflicts.join("\n")
        )))
    }
}
