//! End to end: regions, and the reference jigs of `jigs/` that 2.2 starts
//! with: binary, contract, feature and record.
//!
//! The feature fixture is tehas-flags' example record
//! (fixtures/tehas-flags-example), its entries in the order of their names
//! between the anchors, with specs extracted from it.

mod common;

use std::path::Path;

use common::*;

const RECORD: &str = ".tehas/features.toml";

fn features() -> Fixture {
    scratch(Some("tehas-flags-example"), &["feature"])
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let o = run(dir, args);
    assert!(o.status.success(), "{args:?}: {}{}", out(&o), err(&o));
    out(&o)
}

fn fails(dir: &Path, args: &[&str]) -> String {
    let o = run(dir, args);
    assert_eq!(o.status.code(), Some(1), "{args:?}: {}", out(&o));
    err(&o)
}

fn block(text: &str) -> String {
    let b = text.find("# @jig:begin feature").unwrap();
    let e = text.find("# @jig:end feature").unwrap();
    text[b..e].to_string()
}

/// The block without its begin line.
fn inner(text: &str) -> String {
    let b = block(text);
    b[b.find('\n').unwrap() + 1..].to_string()
}

#[test]
fn a_region_adopts_a_record_that_already_matches() {
    let dir = features();
    let before = read(&dir.join(RECORD));
    let e = fails(&dir, &["check"]);
    assert!(e.contains("lock.toml: out of date"), "{e}");
    assert!(ok(&dir, &["apply"]).contains("wrote 0"));
    assert_eq!(read(&dir.join(RECORD)), before, "the record is unchanged");
    ok(&dir, &["check"]);
    let lock = read(&dir.join(".tehas/jigs/lock.toml"));
    assert!(
        lock.contains("kind = \"region\"") && lock.contains("region = \"feature\""),
        "{lock}"
    );
    assert!(
        !dir.join(".gitattributes").exists(),
        "a region does not make its file generated"
    );
}

#[test]
fn new_puts_the_entry_in_its_place_and_leaves_the_rest() {
    let dir = features();
    ok(&dir, &["apply"]);
    let before = read(&dir.join(RECORD));
    let o = ok(
        &dir,
        &[
            "new",
            "feature",
            "--set",
            "name=gate-chat",
            "--set",
            "state=building",
            "--set",
            "description=Chat at the gate",
            "--set",
            "added=2026-12-14",
            "--set",
            "retire_by=2027-03-01",
        ],
    );
    assert!(o.contains("region feature"), "{o}");
    let now = read(&dir.join(RECORD));
    let b = block(&now);
    let (fast, gate, newb) = (
        b.find("[features.fast-sync]").unwrap(),
        b.find("[features.gate-chat]").unwrap(),
        b.find("[features.new-board]").unwrap(),
    );
    assert!(
        fast < gate && gate < newb,
        "in the order of the names:\n{b}"
    );
    assert!(b.contains(
        "[features.gate-chat]\nstate = \"building\"\ndescription = \"Chat at the gate\"\nadded = 2026-12-14\nretire-by = 2027-03-01\n"
    ));
    let outside = |t: &str| t.replace(&block(t), "");
    assert_eq!(
        outside(&now),
        outside(&before),
        "the author's part is untouched"
    );
    ok(&dir, &["check"]);
}

#[test]
fn a_hand_edit_inside_a_region_is_refused_and_kept() {
    let dir = features();
    ok(&dir, &["apply"]);
    let p = dir.join(RECORD);
    let edited = read(&p).replace("Syncs changed tickets only", "Syncs fast");
    std::fs::write(&p, &edited).unwrap();
    let e = fails(&dir, &["check"]);
    assert!(e.contains("region feature: edited by hand"), "{e}");
    fails(&dir, &["apply"]);
    assert_eq!(read(&p), edited);
}

#[test]
fn a_spec_change_or_removal_rewrites_only_the_block() {
    let dir = features();
    ok(&dir, &["apply"]);
    let spec = dir.join(".tehas/jigs/specs/feature/telemetry.toml");
    std::fs::write(
        &spec,
        read(&spec).replace("Sends usage", "Sends daily usage"),
    )
    .unwrap();
    assert!(fails(&dir, &["check"]).contains("region feature is stale"));
    ok(&dir, &["apply"]);
    assert!(read(&dir.join(RECORD)).contains("Sends daily usage counts"));
    std::fs::remove_file(dir.join(".tehas/jigs/specs/feature/fast-sync.toml")).unwrap();
    ok(&dir, &["apply"]);
    let now = read(&dir.join(RECORD));
    assert!(!now.contains("fast-sync]"));
    assert!(
        now.contains("[removed]\nold-editor = \"2.4.0\""),
        "the rest stays"
    );
    ok(&dir, &["check"]);
}

#[test]
fn an_empty_region_is_filled_and_a_missing_file_is_made() {
    let dir = features();
    let p = dir.join(RECORD);
    let t = read(&p);
    let emptied = t.replace(&block(&t), "# @jig:begin feature\n");
    std::fs::write(&p, &emptied).unwrap();
    assert!(fails(&dir, &["check"]).contains("region feature is empty"));
    ok(&dir, &["apply"]);
    assert_eq!(
        inner(&read(&p)),
        inner(&t),
        "filled with what the specs make"
    );
    std::fs::remove_file(&p).unwrap();
    ok(&dir, &["apply"]);
    let made = read(&p);
    assert!(
        made.starts_with("# @jig:begin feature (tehas-jig apply writes this block"),
        "{made}"
    );
    assert!(made.ends_with("# @jig:end feature\n"));
    ok(&dir, &["check"]);
}

#[test]
fn missing_or_doubled_anchors_are_refused() {
    let dir = features();
    let p = dir.join(RECORD);
    let t = read(&p);
    std::fs::write(&p, t.replace("# @jig:end feature\n", "")).unwrap();
    let e = fails(&dir, &["apply"]);
    assert!(
        e.contains(
            "each of `# @jig:begin feature` and `# @jig:end feature` must be in the file once"
        ),
        "{e}"
    );
    std::fs::write(&p, format!("{t}# @jig:end feature\n")).unwrap();
    fails(&dir, &["apply"]);
    let bare = t
        .replace(&block(&t), "")
        .replace("# @jig:end feature\n", "");
    std::fs::write(&p, &bare).unwrap();
    let e = fails(&dir, &["check"]);
    assert!(
        e.contains("has no region feature: add a line `# @jig:begin feature`"),
        "{e}"
    );
    assert_eq!(read(&p), bare, "nothing written");
}

#[test]
fn a_region_and_a_whole_file_never_share_a_path() {
    let dir = empty_with(&["feature"]);
    let jt = dir.join(".tehas/jigs/feature/jig.toml");
    std::fs::write(
        &jt,
        read(&jt).replace(
            "path = \".tehas/features.toml\"",
            "path = \"{{ name }}.toml\"",
        ),
    )
    .unwrap();
    let e = fails(&dir, &["list"]);
    assert!(
        e.contains("a region's path is one fixed path, not a template"),
        "{e}"
    );
}

/// Every reference jig writes its own example spec, and `check` then lists
/// only what is left to fill.
#[test]
fn each_reference_jig_writes_its_example() {
    for jig in ["binary", "contract", "feature", "record", "fuzz-target"] {
        let dir = empty_with(&[jig]);
        let o = run(&dir, &["show", jig, "--json"]);
        assert!(o.status.success(), "{jig}: {}", err(&o));
        let v: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
        let ex: toml::Table = toml::from_str(v["example"].as_str().unwrap()).unwrap();
        let mut args = vec!["new".to_string(), jig.to_string()];
        for (k, val) in &ex {
            let items = match val {
                toml::Value::Array(a) => a.clone(),
                other => vec![other.clone()],
            };
            for item in items {
                let s = match item {
                    toml::Value::String(s) => s,
                    other => other.to_string(),
                };
                args.push("--set".into());
                args.push(format!("{k}={s}"));
            }
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let o = run(&dir, &args);
        assert!(o.status.success(), "{jig}: {}", err(&o));
        let c = run(&dir, &["check"]);
        let problems: Vec<String> = err(&c)
            .lines()
            .filter(|l| !l.contains("left to fill") && !l.contains(" problem"))
            .map(String::from)
            .collect();
        assert!(problems.is_empty(), "{jig}: {problems:?}");
    }
}

#[test]
fn the_contract_jig_writes_json_with_our_schema_header() {
    let dir = empty_with(&["contract"]);
    ok(
        &dir,
        &[
            "new",
            "contract",
            "--set",
            "name=runner-claim",
            "--set",
            "repo=tehas-factory",
            "--set",
            "title=tehas runner claim --json",
            "--set",
            "description=The attempt a runner takes, version 1.",
            "--set",
            "test=console/tests/json_contract.rs",
        ],
    );
    let s: serde_json::Value =
        serde_json::from_str(&read(&dir.join("api/runner-claim.schema.json"))).unwrap();
    assert_eq!(s["$schema"], "https://json-schema.org/draft/2020-12/schema");
    assert_eq!(
        s["$id"],
        "https://github.com/tehas-app/tehas-factory/api/runner-claim.schema.json"
    );
    assert_eq!(s["additionalProperties"], false);
    assert_eq!(s["properties"]["api"]["const"], 1);
    assert!(
        s["description"]
            .as_str()
            .unwrap()
            .contains("console/tests/json_contract.rs checks the samples")
    );
    let sample: serde_json::Value =
        serde_json::from_str(&read(&dir.join("api/runner-claim.sample.json"))).unwrap();
    assert_eq!(sample, serde_json::json!({"api": 1}));
}

#[test]
fn the_record_jig_writes_a_status_line_the_standard_reads() {
    let dir = empty_with(&["record"]);
    ok(
        &dir,
        &[
            "new",
            "record",
            "--set",
            "slug=gh-wrapper",
            "--set",
            "kind=plan",
            "--set",
            "date=2026-12-14",
            "--set",
            "title=The gh wrapper",
            "--set",
            "issue=#4860",
        ],
    );
    let t = read(&dir.join("docs/plans/2026-12-14-gh-wrapper.md"));
    assert!(t.starts_with("# The gh wrapper\n\nStatus: draft\nDate: 2026-12-14. Issue #4860.\n\n**Goal:** TODO(jig)"), "{t}");
    let e = fails(
        &dir,
        &[
            "new",
            "record",
            "--set",
            "slug=x",
            "--set",
            "kind=memo",
            "--set",
            "date=2026-02-30",
            "--set",
            "title=X",
        ],
    );
    assert!(e.contains("kind: \"memo\" is not one of plan, spec"), "{e}");
    assert!(e.contains("date: \"2026-02-30\" is not a date"), "{e}");
}

/// tehas-jig keeps its own command line with the binary jig: its C10 test,
/// tests/c10_tehas_jig.rs, is generated, and this repository's check is clean.
#[test]
fn this_repository_passes_its_own_check() {
    let o = std::process::Command::new(BIN)
        .args(["--root", ROOT, "check"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", err(&o));
}

/// What the Rust jigs write is already as rustfmt writes it, so `cargo fmt`
/// in a repository never turns a generated file into a hand edit.
#[test]
fn the_rust_the_jigs_write_is_rustfmt_clean() {
    let dir = empty_with(&["binary", "fuzz-target"]);
    ok(
        &dir,
        &[
            "new",
            "binary",
            "--set",
            "name=demo",
            "--set",
            "program=demo",
            "--set",
            "bin=demo",
            "--set",
            "about=a demo",
            "--set",
            "main=src/main.rs",
            "--set",
            "commands=greet: say hello",
            "--set",
            "commands=dev-up: start it",
            "--set",
            "version_is_package=false",
        ],
    );
    ok(
        &dir,
        &[
            "new",
            "fuzz-target",
            "--set",
            "name=day_book",
            "--set",
            "crate=tehas_core",
            "--set",
            "doc=One line.",
        ],
    );
    let files = [
        "src/main.rs",
        "tests/c10_demo.rs",
        "fuzz/fuzz_targets/day_book.rs",
    ];
    let o = std::process::Command::new("rustfmt")
        .args(["--check", "--edition", "2024"])
        .args(files.iter().map(|f| dir.join(f)))
        .output()
        .expect("rustfmt runs");
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
}

/// The skill an agent loads names only commands and flags the program has,
/// and every command an agent uses.
#[test]
fn the_skill_names_the_commands_the_program_has() {
    let o = std::process::Command::new(BIN)
        .arg("skill")
        .output()
        .unwrap();
    assert!(o.status.success());
    let skill = out(&o);
    assert!(skill.starts_with("---\nname: tehas-jig\ndescription: "));
    let help = out(&std::process::Command::new(BIN)
        .arg("--help")
        .output()
        .unwrap());
    for cmd in ["list", "show", "new", "apply", "check"] {
        assert!(
            skill.contains(&format!("tehas-jig {cmd}")),
            "the skill names {cmd}"
        );
        assert!(
            help.contains(&format!("\n  {cmd}")),
            "the program has {cmd}"
        );
    }
    for flag in ["--set", "--spec", "--json"] {
        assert!(help.contains(flag), "the program has {flag}");
    }
    let named: Vec<&str> = skill
        .match_indices("`tehas-jig ")
        .map(|(i, _)| skill[i + 11..].split([' ', '`']).next().unwrap())
        .collect();
    for n in named {
        assert!(
            help.contains(&format!("\n  {n}")),
            "the skill names `{n}`, which the program lacks"
        );
    }
}

/// A jig with a region and no specs yet makes no file: an empty
/// features.toml would say the repository has no features.
#[test]
fn a_region_with_no_specs_makes_no_file() {
    let dir = empty_with(&["feature"]);
    ok(&dir, &["apply"]);
    assert!(!dir.join(RECORD).exists());
    ok(&dir, &["check"]);
}

#[test]
fn a_jig_without_specs_needs_no_specs_line() {
    let dir = scratch(None, &["record", "contract"]);
    std::fs::write(
        dir.join(".tehas/jigs/jigs.toml"),
        "[jigs.record]\nsource = \"own\"\n\n[jigs.contract]\nsource = \"own\"\n",
    )
    .unwrap();
    ok(&dir, &["apply"]);
    ok(&dir, &["check"]);
    ok(
        &dir,
        &[
            "new",
            "record",
            "--set",
            "date=2026-12-15",
            "--set",
            "kind=plan",
            "--set",
            "slug=probe",
            "--set",
            "title=Probe",
        ],
    );
    assert!(
        dir.join(".tehas/jigs/specs/record/probe.toml").is_file(),
        "the spec goes to the default folder"
    );
}

#[test]
fn show_marks_an_optional_field_without_calling_it_required() {
    let dir = empty_with(&["record"]);
    let o = ok(&dir, &["show", "record"]);
    let line = o
        .lines()
        .find(|l| l.trim_start().starts_with("issue:"))
        .unwrap();
    assert!(
        line.contains("optional") && !line.contains("required"),
        "{line}"
    );
}

/// The `port` jig: a port, its `Faulty` wrapper and its laws from one spec,
/// built and tested as a crate. The fixture is a crate whose scaffolds an
/// author filled in, without the generated files.
#[test]
fn a_port_from_its_spec_builds_and_its_wrapper_fails_what_it_is_told() {
    let dir = scratch(Some("port-demo"), &["port"]);
    ok(&dir, &["apply"]);
    ok(&dir, &["check"]);
    let target = dir.join("target");
    for args in [
        &["test", "--quiet", "--offline"][..],
        &[
            "clippy",
            "--quiet",
            "--offline",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ][..],
    ] {
        let o = std::process::Command::new("cargo")
            .args(args)
            .current_dir(&*dir)
            .env("CARGO_TARGET_DIR", &target)
            .output()
            .expect("cargo runs");
        assert!(o.status.success(), "cargo {args:?}: {}{}", out(&o), err(&o));
    }
    let files: Vec<_> = ["port", "faulty", "run_laws", "mod", "laws"]
        .iter()
        .map(|f| dir.join(format!("src/harness/{f}.rs")))
        .collect();
    let o = std::process::Command::new("rustfmt")
        .args(["--check", "--edition", "2024"])
        .args(&files)
        .output()
        .expect("rustfmt runs");
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
}

/// A method added to the spec reaches the trait and the wrapper; a law
/// added to the spec and not written in laws.rs does not compile.
#[test]
fn a_ports_spec_change_reaches_the_trait_and_the_wrapper() {
    let dir = scratch(Some("port-demo"), &["port"]);
    ok(&dir, &["apply"]);
    let spec = dir.join(".tehas/jigs/specs/port/harness.toml");
    let text = read(&spec).replace(
        "methods = [",
        "methods = [\"stop | why: &str | () | stops the run\", ",
    );
    std::fs::write(&spec, text).unwrap();
    fails(&dir, &["check"]);
    ok(&dir, &["apply"]);
    let port = read(&dir.join("src/harness/port.rs"));
    assert!(
        port.contains("fn stop(&mut self, why: &str) -> Result<(), HarnessError>;"),
        "{port}"
    );
    let faulty = read(&dir.join("src/harness/faulty.rs"));
    assert!(faulty.contains("HarnessOp::Stop") && faulty.contains("self.inner.stop(why)"));
    let run = read(&dir.join("src/harness/run_laws.rs"));
    assert!(run.contains("super::laws::a_start_names_an_image"));
}

/// The `jig` jig: a new jig from a spec, listed in jigs.toml by its region,
/// usable at once, and held by check until its template is written.
#[test]
fn a_new_jig_from_the_jig_jig_is_listed_usable_and_held_until_written() {
    let dir = scratch(None, &["jig"]);
    std::fs::write(
        dir.join(".tehas/jigs/jigs.toml"),
        "[jigs.jig]\nsource = \"own\"\n\n# @jig:begin jigs\n# @jig:end jigs\n",
    )
    .unwrap();
    ok(
        &dir,
        &[
            "new",
            "jig",
            "--set",
            "name=route",
            "--set",
            "use=a route file",
            "--set",
            "path=src/routes/{{ name }}.rs",
            "--set",
            "fields=handler | ident | the handler",
            "--set",
            "fields=methods | list of string | its methods",
        ],
    );
    assert!(ok(&dir, &["list"]).contains("route 1 (own): a route file"));
    let schema = read(&dir.join(".tehas/jigs/route/spec.schema.toml"));
    assert!(
        schema.contains("[fields.methods]\ntype = \"list\"\nof = \"string\""),
        "{schema}"
    );
    let e = fails(&dir, &["check"]);
    assert!(e.contains("route.j2:2: left to fill"), "{e}");
    std::fs::write(
        dir.join(".tehas/jigs/route/templates/route.j2"),
        "{{ marker }}\npub async fn {{ handler }}() {}\n",
    )
    .unwrap();
    ok(
        &dir,
        &[
            "new",
            "route",
            "--set",
            "name=keys",
            "--set",
            "handler=list_keys",
        ],
    );
    let f = read(&dir.join("src/routes/keys.rs"));
    assert!(f.ends_with("pub async fn list_keys() {}\n"), "{f}");
    ok(&dir, &["check"]);
}

/// A region jig with no specs leaves a file without its anchors alone: the
/// jig is not used there yet.
#[test]
fn an_unused_region_needs_no_anchors() {
    let dir = scratch(None, &["jig"]);
    std::fs::write(
        dir.join(".tehas/jigs/jigs.toml"),
        "[jigs.jig]\nsource = \"own\"\n",
    )
    .unwrap();
    ok(&dir, &["apply"]);
    ok(&dir, &["check"]);
}
