//! tehas-jig: applies a repository's jigs. A jig is a template plus the
//! schema of its spec, for one shape the repository repeats. The same spec,
//! jig and program give the same bytes. See docs/plans/2026-12-14-plan.md.

mod lock;
mod ops;
mod render;
mod repo;
mod schema;
mod standard;
mod update;
mod util;

use std::process::ExitCode;

const USAGE: &str = "\
usage: tehas-jig [--root <dir>] <command> [<args>]

Applies the jigs in a repository's .tehas/jigs/. A jig writes the
mechanical part of a shape the repository repeats; you write the rest.

commands:
  list [--json]                 the repository's jigs, one line each
  show <jig> [--json]           a jig's spec fields, an example spec, its outputs
  new <jig> [--set k=v]... [--spec <file>] [--json]
                                write a new instance and its spec; --set on a
                                list field adds one item each time
  apply                         render every committed spec again
  check                         fail on drift, hand edits, orphans or a stale lock
  update <jig> [--from <dir>]   move to a newer version of a jig copied into
                                .tehas/jigs/: apply, and merge each scaffold;
                                the old version is the jig at git HEAD, or <dir>
  skill                         print the skill file for coding agents
  help                          this text

options:
  --root <dir>   start looking for .tehas/jigs/ here, not in the current folder
  -h, --help     this text
  --version      the program's version

exit statuses: 0 done; 1 failed or refused; 2 wrong usage.
";

/// A failure: what went wrong, and the exit status it ends with.
#[derive(Debug)]
pub struct Fail {
    pub code: u8,
    pub msg: String,
}

/// A failure of the command (status 1).
pub fn fail(msg: impl Into<String>) -> Fail {
    Fail {
        code: 1,
        msg: msg.into(),
    }
}

/// Wrong usage (status 2): printed with the usage line.
pub fn usage(msg: impl Into<String>) -> Fail {
    Fail {
        code: 2,
        msg: msg.into(),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(f) => {
            for line in f.msg.lines() {
                eprintln!("tehas-jig: {line}");
            }
            if f.code == 2 {
                eprintln!("{}", USAGE.lines().next().unwrap_or_default());
            }
            ExitCode::from(f.code)
        }
    }
}

fn run(args: Vec<String>) -> Result<(), Fail> {
    let mut root: Option<String> = None;
    let mut rest = Vec::new();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" | "help" if rest.is_empty() => {
                print!("{USAGE}");
                return Ok(());
            }
            "--version" if rest.is_empty() => {
                println!("tehas-jig {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--root" if rest.is_empty() => {
                root = Some(it.next().ok_or_else(|| usage("--root needs a folder"))?);
            }
            _ => rest.push(a),
        }
    }
    let Some((cmd, cmd_args)) = rest.split_first() else {
        return Err(usage("no command given"));
    };
    let start = match root {
        Some(r) => std::path::PathBuf::from(r),
        None => std::env::current_dir().map_err(|e| fail(format!("current folder: {e}")))?,
    };
    match cmd.as_str() {
        "list" => {
            let json = flags(cmd_args, &["--json"])?.contains(&"--json");
            ops::list(&repo::Repo::find(&start)?, json)
        }
        "show" => {
            let (pos, json) = one_name(cmd_args, "show")?;
            ops::show(&repo::Repo::find(&start)?, &pos, json)
        }
        "new" => new_args(cmd_args).and_then(|a| ops::new(&repo::Repo::find(&start)?, a)),
        "apply" => {
            flags(cmd_args, &[])?;
            ops::apply(&repo::Repo::find(&start)?)
        }
        "check" => {
            flags(cmd_args, &[])?;
            ops::check(&repo::Repo::find(&start)?)
        }
        "update" => {
            let (name, from) = update_args(cmd_args)?;
            update::update(&repo::Repo::find(&start)?, &name, from.as_deref())
        }
        "skill" => {
            flags(cmd_args, &[])?;
            print!("{}", include_str!("skill.md"));
            Ok(())
        }
        other => Err(usage(format!("unknown command: {other}"))),
    }
}

fn flags<'a>(args: &'a [String], allowed: &[&str]) -> Result<Vec<&'a str>, Fail> {
    args.iter()
        .map(|a| {
            if allowed.contains(&a.as_str()) {
                Ok(a.as_str())
            } else {
                Err(usage(format!("unknown argument: {a}")))
            }
        })
        .collect()
}

fn one_name(args: &[String], cmd: &str) -> Result<(String, bool), Fail> {
    let mut name = None;
    let mut json = false;
    for a in args {
        match a.as_str() {
            "--json" => json = true,
            s if s.starts_with('-') => return Err(usage(format!("unknown argument: {s}"))),
            s if name.is_none() => name = Some(s.to_string()),
            s => return Err(usage(format!("{cmd} takes one jig, not also {s}"))),
        }
    }
    Ok((
        name.ok_or_else(|| usage(format!("{cmd} needs a jig's name")))?,
        json,
    ))
}

fn update_args(args: &[String]) -> Result<(String, Option<String>), Fail> {
    let mut name = None;
    let mut from = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--from" => {
                from = Some(
                    it.next()
                        .ok_or_else(|| usage("--from needs a folder"))?
                        .clone(),
                )
            }
            s if s.starts_with('-') => return Err(usage(format!("unknown argument: {s}"))),
            s if name.is_none() => name = Some(s.to_string()),
            s => return Err(usage(format!("update takes one jig, not also {s}"))),
        }
    }
    Ok((
        name.ok_or_else(|| usage("update needs a jig's name"))?,
        from,
    ))
}

fn new_args(args: &[String]) -> Result<ops::NewArgs, Fail> {
    let mut a = ops::NewArgs::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--json" => a.json = true,
            "--set" => {
                let kv = it.next().ok_or_else(|| usage("--set needs key=value"))?;
                let (k, v) = kv
                    .split_once('=')
                    .ok_or_else(|| usage(format!("--set {kv}: needs key=value")))?;
                a.sets.push((k.to_string(), v.to_string()));
            }
            "--spec" => {
                a.spec = Some(
                    it.next()
                        .ok_or_else(|| usage("--spec needs a file"))?
                        .clone(),
                );
            }
            s if s.starts_with('-') => return Err(usage(format!("unknown argument: {s}"))),
            s if a.jig.is_empty() => a.jig = s.to_string(),
            s => return Err(usage(format!("new takes one jig, not also {s}"))),
        }
    }
    if a.jig.is_empty() {
        return Err(usage("new needs a jig's name"));
    }
    Ok(a)
}
