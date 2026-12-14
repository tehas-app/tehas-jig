//! The commands. `apply` and `check` share one comparison of what the specs
//! make with what is on disk and in the lock; `apply` acts on it, `check`
//! reports it. Nothing is written when anything is refused.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use crate::lock::{Entry, LOCK, Lock};
use crate::render::{MARK, Region, Rendered, render, without_marker};
use crate::repo::{JIGS_DIR, Jig, Kind, Repo};
use crate::schema::{Ty, describe};
use crate::util::{read, read_opt, sha256, walk, write};
use crate::{Fail, fail};

const FILL: &str = "TODO(jig)";
const GITATTRIBUTES: &str = ".gitattributes";
const GA_BEGIN: &str = "# @jig:begin generated (do not edit: tehas-jig apply)";
const GA_END: &str = "# @jig:end generated";

/// One output, with where it came from.
struct Out {
    r: Rendered,
    jig: String,
    version: String,
    spec: String,
}

impl Out {
    fn lock_entry(&self) -> Entry {
        Entry {
            path: self.r.path.clone(),
            kind: self.r.kind,
            jig: self.jig.clone(),
            version: self.version.clone(),
            spec: self.spec.clone(),
            region: self.r.region.as_ref().map(|g| g.name.clone()),
            sha256: sha256(self.r.content.as_bytes()),
        }
    }

    /// Where it goes: the path, and for a region its name.
    fn place(&self) -> String {
        match &self.r.region {
            Some(g) => format!("{} (region {})", self.r.path, g.name),
            None => self.r.path.clone(),
        }
    }
}

struct Planned {
    outs: Vec<Out>,
    errors: Vec<String>,
    jigs: usize,
    specs: usize,
}

/// A spec not yet on disk, for `new`.
struct Extra<'a> {
    jig: &'a str,
    spec: &'a str,
    values: &'a BTreeMap<String, toml::Value>,
}

/// Renders every committed spec of every jig (and `extra`). A region is one
/// output per jig, made of every spec's part in the order of the spec files,
/// and empty when the jig has no specs.
fn plan(repo: &Repo, extra: Option<&Extra>) -> Result<Planned, Fail> {
    let mut p = Planned {
        outs: Vec::new(),
        errors: Vec::new(),
        jigs: 0,
        specs: 0,
    };
    for name in repo.entries.keys() {
        let jig = repo.jig(name)?;
        p.jigs += 1;
        let mut specs: Vec<(String, Option<BTreeMap<String, toml::Value>>)> =
            repo.specs(&jig)?.into_iter().map(|s| (s, None)).collect();
        if let Some(x) = extra.filter(|x| x.jig == name) {
            specs.push((x.spec.to_string(), Some(x.values.clone())));
            specs.sort_by(|a, b| a.0.cmp(&b.0));
        }
        // Each region output's parts, in spec order.
        let mut parts: Vec<Vec<String>> = vec![Vec::new(); jig.outputs.len()];
        for (spec, given) in specs {
            p.specs += 1;
            let values = match given {
                Some(v) => Ok(v),
                None => spec_values(&jig, &spec, &read(&repo.path(&spec))?),
            };
            match values {
                Err(errs) => p.errors.extend(errs),
                Ok(values) => match render(&jig, &spec, &values) {
                    Err(f) => p.errors.push(f.msg),
                    Ok(rs) => {
                        for (i, r) in rs.into_iter().enumerate() {
                            if r.region.is_some() {
                                parts[i].push(r.content);
                            } else {
                                p.outs.push(Out {
                                    r,
                                    jig: jig.name.clone(),
                                    version: jig.version.clone(),
                                    spec: spec.clone(),
                                });
                            }
                        }
                    }
                },
            }
        }
        for (o, parts) in jig.outputs.iter().zip(parts) {
            if o.kind != Kind::Region {
                continue;
            }
            let region = Region {
                name: o.region_name(&jig.name).to_string(),
                comment: o.comment.clone().unwrap_or_default(),
                between: o.between.clone().unwrap_or_default(),
            };
            p.outs.push(Out {
                r: Rendered {
                    path: o.path.clone(),
                    kind: Kind::Region,
                    content: parts.join(&region.between),
                    marker: None,
                    region: Some(region),
                },
                jig: jig.name.clone(),
                version: jig.version.clone(),
                spec: jig.entry.specs.clone(),
            });
        }
    }
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    let mut whole: BTreeMap<&str, &str> = BTreeMap::new();
    for o in &p.outs {
        if let Some(other) = seen.insert(o.place(), &o.spec) {
            p.errors.push(format!(
                "{}: written by two specs, {other} and {}",
                o.place(),
                o.spec
            ));
        }
        if o.r.region.is_none() {
            whole.insert(&o.r.path, &o.spec);
        }
    }
    for o in p.outs.iter().filter(|o| o.r.region.is_some()) {
        if let Some(other) = whole.get(o.r.path.as_str()) {
            p.errors.push(format!(
                "{}: {} writes the whole file, so jig {} can't keep a region in it",
                o.r.path, other, o.jig
            ));
        }
    }
    Ok(p)
}

pub(crate) fn spec_values(
    jig: &Jig,
    spec: &str,
    text: &str,
) -> Result<BTreeMap<String, toml::Value>, Vec<String>> {
    let table: toml::Table = toml::from_str(text).map_err(|e| vec![format!("{spec}: {e}")])?;
    let values = jig.schema.validate(&table).map_err(|errs| {
        errs.into_iter()
            .map(|e| format!("{spec}: {e}"))
            .collect::<Vec<_>>()
    })?;
    let stem = spec
        .rsplit('/')
        .next()
        .and_then(|f| f.strip_suffix(".toml"))
        .unwrap_or_default();
    match values.get(&jig.key) {
        Some(toml::Value::String(k)) if k == stem => Ok(values),
        Some(v) => Err(vec![format!(
            "{spec}: the file is named after its {} field, so it must be {}.toml, not {stem}.toml",
            jig.key,
            v.as_str().unwrap_or("?")
        )]),
        None => Err(vec![format!("{spec}: no {} field", jig.key)]),
    }
}

/// What to do with one path.
enum Act {
    Write {
        path: String,
        content: String,
        why: Why,
    },
    Delete {
        path: String,
    },
    /// Set a region's block in its file (or make the file, holding only it).
    Region {
        path: String,
        region: Region,
        block: String,
        specs: String,
        why: Why,
    },
    Refuse {
        path: String,
        msg: String,
    },
    Fill {
        path: String,
        line: usize,
        text: String,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum Why {
    Missing,
    MissingScaffold,
    Stale,
    Adopt,
}

fn compare(repo: &Repo, p: &Planned, lock: &Lock) -> Result<Vec<Act>, Fail> {
    let mut acts = Vec::new();
    let made: BTreeSet<&str> = p.outs.iter().map(|o| o.r.path.as_str()).collect();
    for o in &p.outs {
        let path = o.r.path.clone();
        let cur = read_opt(&repo.path(&path))?;
        if let Some(g) = &o.r.region {
            let act = |why| Act::Region {
                path: path.clone(),
                region: g.clone(),
                block: o.r.content.clone(),
                specs: o.spec.clone(),
                why,
            };
            let Some(c) = cur else {
                // No file and nothing to put in it: the jig is not used yet.
                if !o.r.content.is_empty() {
                    acts.push(act(Why::Missing));
                }
                continue;
            };
            let range = match g.find(&c) {
                Ok(r) => r,
                // A file without the anchors and nothing to put between
                // them: the jig is not used here yet.
                Err(_)
                    if o.r.content.is_empty()
                        && !c.contains(&g.begin())
                        && !c.contains(&g.end()) =>
                {
                    continue;
                }
                Err(msg) => {
                    acts.push(Act::Refuse { path, msg });
                    continue;
                }
            };
            let now = &c[range];
            if now == o.r.content {
                continue;
            }
            let locked = lock.get(&path, Some(&g.name));
            if locked.is_some_and(|e| e.sha256 == sha256(now.as_bytes())) {
                acts.push(act(Why::Stale));
            } else if now.trim().is_empty() {
                acts.push(act(Why::Adopt));
            } else if locked.is_some() {
                acts.push(Act::Refuse {
                    path,
                    msg: format!(
                        "region {}: edited by hand; the block is written from {}: change a spec there and run tehas-jig apply",
                        g.name, o.spec
                    ),
                });
            } else {
                acts.push(Act::Refuse {
                    path,
                    msg: format!(
                        "region {}: differs from what {} writes from {}; make it match, or empty the block for apply to fill",
                        g.name, o.jig, o.spec
                    ),
                });
            }
            continue;
        }
        match (o.r.kind, cur) {
            (Kind::Generated, None) => acts.push(Act::Write {
                path,
                content: o.r.content.clone(),
                why: Why::Missing,
            }),
            (Kind::Generated, Some(c)) if c == o.r.content => {}
            (Kind::Generated, Some(c)) => {
                let locked = lock.get(&path, None);
                if locked.is_some_and(|e| e.sha256 == sha256(c.as_bytes())) {
                    acts.push(Act::Write {
                        path,
                        content: o.r.content.clone(),
                        why: Why::Stale,
                    });
                } else if without_marker(&o.r) == c {
                    acts.push(Act::Write {
                        path,
                        content: o.r.content.clone(),
                        why: Why::Adopt,
                    });
                } else if locked.is_some() {
                    acts.push(Act::Refuse {
                        path,
                        msg: "edited by hand: a generated file is never edited; change its spec or the jig, and run tehas-jig apply".into(),
                    });
                } else {
                    acts.push(Act::Refuse {
                        path,
                        msg: format!(
                            "exists and differs from what {} writes from {}: a near miss, or not this jig's file; make it match, or remove it",
                            o.jig, o.spec
                        ),
                    });
                }
            }
            (Kind::Scaffold, None) => acts.push(Act::Write {
                path,
                content: o.r.content.clone(),
                why: Why::MissingScaffold,
            }),
            (Kind::Region, _) => {}
            (Kind::Scaffold, Some(c)) => {
                if c.lines()
                    .any(|l| l.starts_with("<<<<<<< ") || l.starts_with(">>>>>>> "))
                {
                    acts.push(Act::Fill {
                        path: path.clone(),
                        line: c
                            .lines()
                            .position(|l| l.starts_with("<<<<<<< "))
                            .unwrap_or(0)
                            + 1,
                        text:
                            "an unresolved merge from tehas-jig update: resolve the <<<<<<< blocks"
                                .into(),
                    });
                }
                for (i, l) in c.lines().enumerate() {
                    if l.contains(FILL) {
                        acts.push(Act::Fill {
                            path: path.clone(),
                            line: i + 1,
                            text: l.trim().to_string(),
                        });
                    }
                }
            }
        }
    }
    for e in &lock.outputs {
        if made.contains(e.path.as_str()) {
            continue;
        }
        if e.kind != Kind::Generated {
            continue;
        }
        match read_opt(&repo.path(&e.path))? {
            None => {}
            Some(c) if sha256(c.as_bytes()) == e.sha256 => {
                acts.push(Act::Delete { path: e.path.clone() })
            }
            Some(_) => acts.push(Act::Refuse {
                path: e.path.clone(),
                msg: format!(
                    "no spec makes it any more ({} is gone), and it was edited by hand; delete it, or restore its spec",
                    e.spec
                ),
            }),
        }
    }
    let locked: BTreeSet<&str> = lock.outputs.iter().map(|e| e.path.as_str()).collect();
    for f in walk(&repo.root)? {
        if made.contains(f.as_str()) || locked.contains(f.as_str()) || f.starts_with(JIGS_DIR) {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(repo.path(&f))
            && text.lines().take(20).any(is_marker)
        {
            acts.push(Act::Refuse {
                    path: f,
                    msg: "marked as generated by tehas-jig, but no spec makes it; delete it, or restore its spec".into(),
                });
        }
    }
    Ok(acts)
}

/// A marker line as `marker_line` writes it, behind any comment start.
fn is_marker(l: &str) -> bool {
    l.split_once(MARK)
        .is_some_and(|(_, rest)| rest.starts_with(" from ") && rest.contains(" with jig "))
}

fn new_lock(p: &Planned) -> Lock {
    let mut l = Lock {
        outputs: p.outs.iter().map(Out::lock_entry).collect(),
    };
    l.sort();
    l
}

/// Writes one act; returns the line to print, if any.
fn act(repo: &Repo, a: &Act) -> Result<Option<String>, Fail> {
    Ok(match a {
        Act::Write { path, content, why } => {
            write(&repo.path(path), content)?;
            let w = match why {
                Why::Missing => "missing",
                Why::MissingScaffold => "scaffold, missing",
                Why::Stale => "its spec or jig changed",
                Why::Adopt => "adopted: the marker line added",
            };
            Some(format!("wrote {path} ({w})"))
        }
        Act::Region {
            path,
            region,
            block,
            specs,
            why,
        } => {
            let full = repo.path(path);
            let text = match read_opt(&full)? {
                None => region.file(block, specs),
                Some(c) => {
                    let r = region.find(&c).map_err(|m| fail(format!("{path}: {m}")))?;
                    format!("{}{block}{}", &c[..r.start], &c[r.end..])
                }
            };
            write(&full, &text)?;
            let w = match why {
                Why::Missing | Why::MissingScaffold => "the file made, holding only the region",
                Why::Stale => "its specs or jig changed",
                Why::Adopt => "filled",
            };
            Some(format!("wrote {path} region {} ({w})", region.name))
        }
        Act::Delete { path } => {
            std::fs::remove_file(repo.path(path)).map_err(|e| fail(format!("{path}: {e}")))?;
            Some(format!("removed {path} (no spec makes it)"))
        }
        Act::Fill { path, line, text } => Some(format!("fill {path}:{line}: {text}")),
        Act::Refuse { .. } => None,
    })
}

/// `.gitattributes` with the block of generated paths set; None when the
/// file need not exist.
fn gitattributes(current: Option<&str>, generated: &[String]) -> Option<String> {
    let block = if generated.is_empty() {
        String::new()
    } else {
        let mut b = format!("{GA_BEGIN}\n");
        for p in generated {
            b.push_str(&format!("/{p} linguist-generated\n"));
        }
        b.push_str(GA_END);
        b.push('\n');
        b
    };
    let cur = current.unwrap_or("");
    let (before, after) = match (cur.find(GA_BEGIN), cur.find(GA_END)) {
        (Some(b), Some(e)) if e > b => {
            let end = e + GA_END.len();
            let end = if cur[end..].starts_with('\n') {
                end + 1
            } else {
                end
            };
            (&cur[..b], &cur[end..])
        }
        _ => (cur, ""),
    };
    let mut out = before.to_string();
    if !block.is_empty() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&block);
    }
    out.push_str(after);
    if out.is_empty() && current.is_none() {
        None
    } else {
        Some(out)
    }
}

fn generated_paths(lock: &Lock) -> Vec<String> {
    let mut v: Vec<String> = lock
        .outputs
        .iter()
        .filter(|e| e.kind == Kind::Generated)
        .map(|e| e.path.clone())
        .collect();
    v.sort();
    v
}

/// What `apply` would refuse, without writing: for `update`, which writes
/// scaffolds before it applies and so must know first that apply will run.
pub(crate) fn apply_refusals(repo: &Repo) -> Result<Vec<String>, Fail> {
    let p = plan(repo, None)?;
    let mut out = p.errors.clone();
    let lock = Lock::read(repo)?;
    for a in compare(repo, &p, &lock)? {
        if let Act::Refuse { path, msg } = a {
            out.push(format!("{path}: {msg}"));
        }
    }
    Ok(out)
}

pub fn apply(repo: &Repo) -> Result<(), Fail> {
    let p = plan(repo, None)?;
    if !p.errors.is_empty() {
        return Err(fail(format!(
            "apply: nothing written:\n{}",
            p.errors.join("\n")
        )));
    }
    let lock = Lock::read(repo)?;
    let acts = compare(repo, &p, &lock)?;
    let refused: Vec<String> = acts
        .iter()
        .filter_map(|a| match a {
            Act::Refuse { path, msg } => Some(format!("{path}: {msg}")),
            _ => None,
        })
        .collect();
    if !refused.is_empty() {
        return Err(fail(format!(
            "apply: nothing written:\n{}",
            refused.join("\n")
        )));
    }
    let (mut wrote, mut removed) = (0, 0);
    for a in &acts {
        match a {
            Act::Write { .. } | Act::Region { .. } => wrote += 1,
            Act::Delete { .. } => removed += 1,
            _ => {}
        }
        if let Some(line) = act(repo, a)? {
            println!("{line}");
        }
    }
    let lock = new_lock(&p);
    lock.write(repo)?;
    let ga_path = repo.path(GITATTRIBUTES);
    let cur = read_opt(&ga_path)?;
    if let Some(ga) = gitattributes(cur.as_deref(), &generated_paths(&lock))
        && cur.as_deref() != Some(ga.as_str())
    {
        write(&ga_path, &ga)?;
    }
    println!(
        "ok: {} outputs from {} specs of {} jigs; wrote {wrote}, removed {removed}",
        p.outs.len(),
        p.specs,
        p.jigs
    );
    Ok(())
}

pub fn check(repo: &Repo) -> Result<(), Fail> {
    let p = plan(repo, None)?;
    let mut problems: Vec<String> = p.errors.clone();
    let lock = Lock::read(repo)?;
    for a in compare(repo, &p, &lock)? {
        problems.push(match a {
            Act::Write { path, why: Why::Missing, .. } => {
                format!("{path}: missing; run tehas-jig apply")
            }
            Act::Write { path, why: Why::MissingScaffold, .. } => format!(
                "{path}: scaffold missing; run tehas-jig apply to write it again, or remove its spec"
            ),
            Act::Write { path, why: Why::Stale, .. } => {
                format!("{path}: stale: its spec or jig changed; run tehas-jig apply")
            }
            Act::Write { path, why: Why::Adopt, .. } => format!(
                "{path}: not adopted yet: it is the jig's output but for the marker line; run tehas-jig apply"
            ),
            Act::Delete { path } => {
                format!("{path}: no spec makes it any more; run tehas-jig apply to delete it")
            }
            Act::Region { path, region, why: Why::Missing | Why::MissingScaffold, .. } => format!(
                "{path}: missing; it holds region {}; run tehas-jig apply", region.name
            ),
            Act::Region { path, region, why: Why::Adopt, .. } => format!(
                "{path}: region {} is empty; run tehas-jig apply to fill it", region.name
            ),
            Act::Region { path, region, why: Why::Stale, .. } => format!(
                "{path}: region {} is stale: its specs or jig changed; run tehas-jig apply",
                region.name
            ),
            Act::Refuse { path, msg } => format!("{path}: {msg}"),
            Act::Fill { path, line, text } => {
                format!("{path}:{line}: left to fill: {text}")
            }
        });
    }
    let want = new_lock(&p);
    if p.errors.is_empty() && want != lock {
        problems.push(format!("{LOCK}: out of date; run tehas-jig apply"));
    }
    let cur = read_opt(&repo.path(GITATTRIBUTES))?;
    let ga = gitattributes(cur.as_deref(), &generated_paths(&want));
    if p.errors.is_empty() && ga != cur && !(ga.is_none() && cur.is_none()) {
        problems.push(format!(
            "{GITATTRIBUTES}: its generated block is out of date; run tehas-jig apply"
        ));
    }
    if problems.is_empty() {
        println!(
            "ok: {} outputs from {} specs of {} jigs",
            p.outs.len(),
            p.specs,
            p.jigs
        );
        Ok(())
    } else {
        let n = problems.len();
        let mut msg: Vec<String> = problems
            .into_iter()
            .map(|x| format!("check: {x}"))
            .collect();
        msg.push(format!(
            "check: {n} problem{}",
            if n == 1 { "" } else { "s" }
        ));
        Err(fail(msg.join("\n")))
    }
}

pub fn list(repo: &Repo, json: bool) -> Result<(), Fail> {
    let mut rows = Vec::new();
    for name in repo.entries.keys() {
        let j = repo.jig(name)?;
        rows.push(j);
    }
    if json {
        let v: Vec<_> = rows
            .iter()
            .map(|j| json!({"name": j.name, "version": j.version, "source": j.entry.source, "use": j.use_line}))
            .collect();
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
    } else if rows.is_empty() {
        println!("no jigs: list them in {JIGS_DIR}/jigs.toml");
    } else {
        for j in rows {
            println!(
                "{} {} ({}): {}",
                j.name, j.version, j.entry.source, j.use_line
            );
        }
    }
    Ok(())
}

fn example(j: &Jig) -> Result<String, Fail> {
    let mut t = toml::Table::new();
    for (name, f) in &j.schema.fields {
        let v = f
            .example
            .clone()
            .or_else(|| f.default.clone())
            .unwrap_or_else(|| match f.ty {
                Ty::Bool => toml::Value::Boolean(false),
                Ty::Int => toml::Value::Integer(f.min.unwrap_or(0)),
                Ty::Enum => toml::Value::String(f.values[0].clone()),
                Ty::List => toml::Value::Array(Vec::new()),
                Ty::Path => toml::Value::String("example/path".into()),
                Ty::Ident | Ty::String => toml::Value::String("example".into()),
                Ty::Date => toml::Value::String("2026-01-01".into()),
            });
        t.insert(name.clone(), v);
    }
    toml::to_string(&t).map_err(|e| fail(e.to_string()))
}

pub fn show(repo: &Repo, name: &str, json: bool) -> Result<(), Fail> {
    let j = repo.jig(name)?;
    let ex = example(&j)?;
    if json {
        let fields: Vec<_> = j
            .schema
            .fields
            .iter()
            .map(|(n, f)| {
                json!({"name": n, "type": f.ty.word(), "of": f.of.map(|t| t.word()),
                       "values": f.values, "default": f.default, "min": f.min, "max": f.max,
                       "doc": f.doc})
            })
            .collect();
        let outputs: Vec<_> = j
            .outputs
            .iter()
            .map(|o| json!({"kind": o.kind.word(), "path": o.path}))
            .collect();
        let v = json!({"name": j.name, "version": j.version, "source": j.entry.source,
                       "use": j.use_line, "key": j.key, "specs": j.entry.specs,
                       "fields": fields, "outputs": outputs, "example": ex});
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
        return Ok(());
    }
    println!(
        "{} {} ({}): {}",
        j.name, j.version, j.entry.source, j.use_line
    );
    println!("\nspec fields (the file is named after `{}`):", j.key);
    for (n, f) in &j.schema.fields {
        let d = match &f.default {
            Some(v) => format!(", default {v}"),
            None if f.optional => String::new(),
            None => ", required".to_string(),
        };
        let doc = if f.doc.is_empty() {
            String::new()
        } else {
            format!(": {}", f.doc)
        };
        println!("  {n}: {}{d}{doc}", describe(f));
    }
    println!("\noutputs:");
    for o in &j.outputs {
        println!("  {} {}", o.kind.word(), o.path);
    }
    println!(
        "\nexample spec, as {}/<{}>.toml:\n{ex}",
        j.entry.specs, j.key
    );
    Ok(())
}

#[derive(Default)]
pub struct NewArgs {
    pub jig: String,
    pub sets: Vec<(String, String)>,
    pub spec: Option<String>,
    pub json: bool,
}

pub fn new(repo: &Repo, a: NewArgs) -> Result<(), Fail> {
    let j = repo.jig(&a.jig)?;
    let mut table: toml::Table = match &a.spec {
        Some(f) => toml::from_str(&read(std::path::Path::new(f))?)
            .map_err(|e| fail(format!("{f}: {e}")))?,
        None => toml::Table::new(),
    };
    for (k, raw) in &a.sets {
        let v = j.schema.parse_set(k, raw).map_err(fail)?;
        if j.schema.fields[k].ty == Ty::List {
            match table
                .entry(k.clone())
                .or_insert_with(|| toml::Value::Array(Vec::new()))
            {
                toml::Value::Array(items) => items.push(v),
                _ => return Err(fail(format!("{k}: a list field"))),
            }
        } else {
            table.insert(k.clone(), v);
        }
    }
    let values = j
        .schema
        .validate(&table)
        .map_err(|errs| fail(format!("new: nothing written:\n{}", errs.join("\n"))))?;
    let key = values[&j.key].as_str().unwrap_or_default().to_string();
    let spec = format!("{}/{key}.toml", j.entry.specs);
    if repo.path(&spec).exists() {
        return Err(fail(format!(
            "new: nothing written:\n{spec}: exists; edit it and run tehas-jig apply"
        )));
    }
    let p = plan(
        repo,
        Some(&Extra {
            jig: &j.name,
            spec: &spec,
            values: &values,
        }),
    )?;
    if !p.errors.is_empty() {
        return Err(fail(format!(
            "new: nothing written:\n{}",
            p.errors.join("\n")
        )));
    }
    // The new spec's own files, and this jig's regions.
    let mine = |o: &&Out| o.spec == spec || (o.jig == j.name && o.r.region.is_some());
    let ours: BTreeSet<String> = p.outs.iter().filter(mine).map(Out::place).collect();
    let mut refused = Vec::new();
    for o in p.outs.iter().filter(|o| o.spec == spec) {
        if repo.path(&o.r.path).exists() {
            refused.push(format!("{}: exists; new writes only new files", o.r.path));
        }
    }
    let lock = Lock::read(repo)?;
    let acts: Vec<Act> = compare(repo, &p, &lock)?
        .into_iter()
        .filter(|a| match a {
            Act::Write { path, .. } | Act::Refuse { path, .. } => ours.contains(path),
            Act::Region { path, region, .. } => {
                ours.contains(&format!("{path} (region {})", region.name))
            }
            _ => false,
        })
        .collect();
    for a in &acts {
        if let Act::Refuse { path, msg } = a {
            refused.push(format!("{path}: {msg}"));
        }
    }
    if !refused.is_empty() {
        return Err(fail(format!(
            "new: nothing written:\n{}",
            refused.join("\n")
        )));
    }
    let mut lines = Vec::new();
    for a in &acts {
        if let Some(l) = act(repo, a)? {
            lines.push(l);
        }
    }
    write(
        &repo.path(&spec),
        &toml::to_string(&values).map_err(|e| fail(e.to_string()))?,
    )?;
    let mut lock = lock;
    let fresh: Vec<Entry> = p.outs.iter().filter(mine).map(Out::lock_entry).collect();
    lock.outputs.retain(|e| {
        fresh
            .iter()
            .all(|f| (&f.path, &f.region) != (&e.path, &e.region))
    });
    lock.outputs.extend(fresh);
    lock.sort();
    lock.write(repo)?;
    let ga_path = repo.path(GITATTRIBUTES);
    let cur = read_opt(&ga_path)?;
    if let Some(ga) = gitattributes(cur.as_deref(), &generated_paths(&lock))
        && cur.as_deref() != Some(ga.as_str())
    {
        write(&ga_path, &ga)?;
    }
    let rendered: Vec<&Rendered> = p
        .outs
        .iter()
        .filter(|o| o.spec == spec)
        .map(|o| &o.r)
        .collect();
    let mut fill = Vec::new();
    for r in rendered.iter().filter(|r| r.kind == Kind::Scaffold) {
        for (i, l) in r.content.lines().enumerate() {
            if l.contains(FILL) {
                fill.push((r.path.clone(), i + 1, l.trim().to_string()));
            }
        }
    }
    if a.json {
        let v = json!({
            "spec": spec,
            "written": rendered.iter().map(|r| json!({"path": r.path, "kind": r.kind.word()})).collect::<Vec<_>>(),
            "regions": acts.iter().filter_map(|a| match a {
                Act::Region { path, region, .. } => Some(json!({"path": path, "region": region.name})),
                _ => None,
            }).collect::<Vec<_>>(),
            "fill": fill.iter().map(|(p, l, t)| json!({"path": p, "line": l, "text": t})).collect::<Vec<_>>(),
        });
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
    } else {
        println!("wrote {spec} (the spec)");
        for l in &lines {
            println!("{l}");
        }
        for (p, l, t) in &fill {
            println!("fill {p}:{l}: {t}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gitattributes_block_is_replaced_in_place() {
        let cur = "*.rs text\n# @jig:begin generated (do not edit: tehas-jig apply)\n/old linguist-generated\n# @jig:end generated\n*.md text\n";
        let out = gitattributes(Some(cur), &["a/b.rs".into()]).unwrap();
        assert_eq!(
            out,
            "*.rs text\n# @jig:begin generated (do not edit: tehas-jig apply)\n/a/b.rs linguist-generated\n# @jig:end generated\n*.md text\n"
        );
        let gone = gitattributes(Some(&out), &[]).unwrap();
        assert_eq!(gone, "*.rs text\n*.md text\n");
        assert_eq!(gitattributes(None, &[]), None);
    }
}
