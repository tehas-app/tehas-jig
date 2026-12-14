//! A repository's jigs: `.tehas/jigs/jigs.toml` and each jig's folder.
//!
//! ```toml
//! # .tehas/jigs/jigs.toml
//! [jigs.fuzz-target]
//! source = "own"          # "own", or the standard line it is vendored from
//! specs = "fuzz/specs"    # the folder of this jig's specs, one .toml each;
//!                         # .tehas/jigs/specs/<jig> if left out
//! ```
//!
//! ```toml
//! # .tehas/jigs/fuzz-target/jig.toml
//! name = "fuzz-target"
//! version = "1"
//! use = "a cargo-fuzz target over <crate>::fuzz::<name>"
//! key = "name"            # the field that names the spec file
//!
//! [[output]]
//! kind = "generated"      # generated: the jig's; scaffold: the author's after
//! path = "fuzz/fuzz_targets/{{ name }}.rs"
//! template = "target.rs.j2"
//! comment = "//"          # how a generated file's marker line starts
//!
//! [[output]]
//! kind = "region"         # a block in a hand-written file, from every spec
//! path = "fuzz/Cargo.toml" # one fixed path, no template
//! template = "bin.toml.j2" # rendered once per spec, in the order of the keys
//! comment = "#"           # how the anchor lines start
//! region = "fuzz-bins"    # the anchors' name; the jig's name if left out
//! between = "\n"          # put between two specs' parts; nothing if left out
//! ```
//!
//! A region lives between `<comment> @jig:begin <region>` and
//! `<comment> @jig:end <region>`, each once in the file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::schema::{Schema, Ty, ident};
use crate::util::{check_rel, read};

use crate::util::read_opt as read_opt_str;
use crate::{Fail, fail};

pub const JIGS_DIR: &str = ".tehas/jigs";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JigsToml {
    #[serde(default)]
    jigs: BTreeMap<String, Entry>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub source: String,
    /// Empty in the file means the default, `.tehas/jigs/specs/<jig>`.
    #[serde(default)]
    pub specs: String,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Generated,
    Scaffold,
    Region,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Generated => "generated",
            Kind::Scaffold => "scaffold",
            Kind::Region => "region",
        }
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct OutputDef {
    pub kind: Kind,
    pub path: String,
    pub template: String,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub between: Option<String>,
}

impl OutputDef {
    /// A region's anchor name.
    pub fn region_name<'a>(&'a self, jig: &'a str) -> &'a str {
        self.region.as_deref().unwrap_or(jig)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JigToml {
    name: String,
    version: String,
    #[serde(rename = "use")]
    use_line: String,
    key: String,
    #[serde(rename = "output")]
    outputs: Vec<OutputDef>,
}

pub struct Jig {
    pub name: String,
    pub version: String,
    pub use_line: String,
    pub key: String,
    pub outputs: Vec<OutputDef>,
    pub schema: Schema,
    pub templates: BTreeMap<String, String>,
    pub entry: Entry,
}

pub struct Repo {
    pub root: PathBuf,
    pub entries: BTreeMap<String, Entry>,
    /// Where each jig of the standard is read from, and its name in
    /// messages; a jig of the repository's own is not here.
    pub bases: BTreeMap<String, (PathBuf, String)>,
    /// The line's head, read once, for a follower.
    pub line: Option<crate::standard::At>,
    _scratch: Option<crate::standard::Scratch>,
}

impl Repo {
    /// The nearest folder at or above `start` that has `.tehas/jigs/jigs.toml`.
    pub fn find(start: &Path) -> Result<Repo, Fail> {
        let mut dir = start
            .canonicalize()
            .map_err(|e| fail(format!("{}: {e}", start.display())))?;
        loop {
            let f = dir.join(JIGS_DIR).join("jigs.toml");
            if f.is_file() {
                let mut j: JigsToml = toml::from_str(&read(&f)?)
                    .map_err(|e| fail(format!("{JIGS_DIR}/jigs.toml: {e}")))?;
                for (name, e) in j.jigs.iter_mut() {
                    if e.specs.is_empty() {
                        e.specs = format!("{JIGS_DIR}/specs/{name}");
                    }
                    ident(name).map_err(|m| fail(format!("{JIGS_DIR}/jigs.toml: jig {m}")))?;
                    check_rel(&e.specs)
                        .map_err(|m| fail(format!("{JIGS_DIR}/jigs.toml: {name}.specs: {m}")))?;
                }
                let mut repo = Repo {
                    root: dir,
                    entries: j.jigs,
                    bases: BTreeMap::new(),
                    line: None,
                    _scratch: None,
                };
                repo.resolve_standard()?;
                return Ok(repo);
            }
            if !dir.pop() {
                return Err(fail(
                    "no .tehas/jigs/jigs.toml here or in a parent folder; a repository lists its jigs there",
                ));
            }
        }
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    pub fn jig(&self, name: &str) -> Result<Jig, Fail> {
        let entry = self.entries.get(name).ok_or_else(|| {
            fail(format!(
                "no jig {name}; this repository has {}",
                if self.entries.is_empty() {
                    "none".to_string()
                } else {
                    self.entries.keys().cloned().collect::<Vec<_>>().join(", ")
                }
            ))
        })?;
        if let Some((base, label)) = self.bases.get(name) {
            return Self::jig_in(name, base, label, entry);
        }
        let dir = format!("{JIGS_DIR}/{name}");
        Self::jig_in(name, &self.path(&dir), &dir, entry)
    }

    /// Finds where each jig of the standard is read from (std5
    /// repository.md §10): a follower reads the line's latest stamp, a
    /// frozen repository its vendored and pinned copy.
    fn resolve_standard(&mut self) -> Result<(), Fail> {
        use crate::standard::{
            At, POINTER, PROGRAM, Scratch, check_pins, check_program, pointer, source,
        };
        let shared: Vec<(String, String)> = self
            .entries
            .iter()
            .filter(|(_, e)| e.source != "own")
            .map(|(n, e)| (n.clone(), e.source.clone()))
            .collect();
        if shared.is_empty() {
            return Ok(());
        }
        let p = pointer(&self.root)?.ok_or_else(|| {
            fail(format!(
                "{JIGS_DIR}/jigs.toml: jig {} comes from the standard, and the repository has no {POINTER} naming the line it follows",
                shared[0].0
            ))
        })?;
        for (name, src) in &shared {
            if *src != p.version {
                return Err(fail(format!(
                    "{JIGS_DIR}/jigs.toml: jig {name} has source = {src:?}; it is \"own\", or the line {POINTER} follows, {:?}",
                    p.version
                )));
            }
        }
        let line = p.version.clone();
        if p.stamp.is_some() {
            check_program(
                read_opt_str(&self.path(&format!("{JIGS_DIR}/{PROGRAM}")))?.as_deref(),
                &format!("{JIGS_DIR}/{PROGRAM}"),
            )?;
            for (name, _) in &shared {
                check_pins(&self.root, &format!("{JIGS_DIR}/{name}"), &p.sha256)?;
            }
            let prog = format!("{JIGS_DIR}/{PROGRAM}");
            let bytes = std::fs::read(self.path(&prog)).unwrap_or_default();
            if p.sha256.get(&prog).map(String::as_str) != Some(crate::util::sha256(&bytes).as_str())
            {
                return Err(fail(format!(
                    "{prog}: not pinned in {POINTER}, or edited; vendor it with dot_tehas.py sync"
                )));
            }
            return Ok(());
        }
        // A follower: nothing vendored, the line's head read once.
        for (name, _) in &shared {
            let dir = format!("{JIGS_DIR}/{name}");
            if self.path(&dir).exists() {
                return Err(fail(format!(
                    "{dir}: a follower of {line} reads the standard's jig {name} from the line, and keeps no copy; delete the folder, or freeze the repository at a stamp (dot_tehas.py sync --stamp)"
                )));
            }
        }
        let at = At::head(&source(&p), &line)?;
        for n in &at.notes {
            eprintln!("tehas-jig: {n}");
        }
        let prog = format!("{line}/jigs/{PROGRAM}");
        let text = at
            .show(&prog)?
            .map(|b| String::from_utf8_lossy(&b).to_string());
        check_program(
            text.as_deref(),
            &format!("tehas-standard {}:{prog}", at.stamp),
        )?;
        let scratch = Scratch::new("standard")?;
        for (name, _) in &shared {
            let into = scratch.0.join(name);
            let dir = format!("{line}/jigs/{name}");
            if !at.extract(&dir, &into)? {
                return Err(fail(format!(
                    "{JIGS_DIR}/jigs.toml: jig {name}: tehas-standard {} has no {dir}",
                    at.stamp
                )));
            }
            self.bases.insert(
                name.clone(),
                (into, format!("tehas-standard {}:{dir}", at.stamp)),
            );
        }
        self._scratch = Some(scratch);
        self.line = Some(at);
        Ok(())
    }

    /// A jig read from `base`, a folder of `jig.toml`, `spec.schema.toml`
    /// and `templates/`, named `label` in messages: the repository's own
    /// copy, or an older version for `update`.
    pub fn jig_in(name: &str, base: &Path, label: &str, entry: &Entry) -> Result<Jig, Fail> {
        let dir = label;
        let at = |f: &str| format!("{dir}/{f}");
        let file = |f: &str| base.join(f);
        let jt: JigToml = toml::from_str(&read(&file("jig.toml"))?)
            .map_err(|e| fail(format!("{}: {e}", at("jig.toml"))))?;
        if jt.name != name {
            return Err(fail(format!(
                "{}: name is {:?}, but the folder is {name}",
                at("jig.toml"),
                jt.name
            )));
        }
        let schema = Schema::parse(&read(&file("spec.schema.toml"))?)
            .map_err(|e| fail(format!("{}: {e}", at("spec.schema.toml"))))?;
        match schema.fields.get(&jt.key).map(|f| f.ty) {
            Some(Ty::Ident) => {}
            _ => {
                return Err(fail(format!(
                    "{}: key {:?} must name an ident field of the spec",
                    at("jig.toml"),
                    jt.key
                )));
            }
        }
        if jt.outputs.is_empty() {
            return Err(fail(format!(
                "{}: a jig writes at least one output",
                at("jig.toml")
            )));
        }
        let mut templates = BTreeMap::new();
        let mut regions = std::collections::BTreeSet::new();
        for o in &jt.outputs {
            let bad = |m: &str| fail(format!("{}: output {}: {m}", at("jig.toml"), o.path));
            if o.kind != Kind::Scaffold && o.comment.as_deref().is_none_or(str::is_empty) {
                return Err(bad(&format!(
                    "a {} output needs `comment`, how its {} line starts",
                    o.kind.word(),
                    if o.kind == Kind::Region {
                        "anchor"
                    } else {
                        "marker"
                    }
                )));
            }
            if o.kind == Kind::Region {
                if o.path.contains("{{") || o.path.contains("{%") {
                    return Err(bad("a region's path is one fixed path, not a template"));
                }
                check_rel(&o.path).map_err(|m| bad(&m))?;
                let r = o.region_name(&jt.name);
                ident(r).map_err(|m| bad(&format!("region {m}")))?;
                if !regions.insert((o.path.clone(), r.to_string())) {
                    return Err(bad(&format!("region {r} is named twice in this file")));
                }
            } else if o.region.is_some() || o.between.is_some() {
                return Err(bad("only a region has `region` and `between`"));
            }
            check_rel(&o.template)
                .map_err(|m| fail(format!("{}: template {m}", at("jig.toml"))))?;
            let t = format!("templates/{}", o.template);
            templates.insert(o.template.clone(), read(&file(&t))?);
        }
        Ok(Jig {
            name: jt.name,
            version: jt.version,
            use_line: jt.use_line,
            key: jt.key,
            outputs: jt.outputs,
            schema,
            templates,
            entry: entry.clone(),
        })
    }

    /// The jig's spec files, relative and sorted.
    pub fn specs(&self, jig: &Jig) -> Result<Vec<String>, Fail> {
        let dir = self.path(&jig.entry.specs);
        let rd = match std::fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(fail(format!("{}: {e}", jig.entry.specs))),
        };
        let mut out = Vec::new();
        for e in rd {
            let e = e.map_err(|e| fail(format!("{}: {e}", jig.entry.specs)))?;
            let n = e.file_name().to_string_lossy().to_string();
            if n.ends_with(".toml") && e.path().is_file() {
                out.push(format!("{}/{n}", jig.entry.specs));
            }
        }
        out.sort();
        Ok(out)
    }
}
