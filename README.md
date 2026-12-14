# tehas-jig

Jigs: deterministic generators that coding agents run for the shapes our
repositories repeat (a route, a binary, a test script, a check, a fuzz
target), so an agent writes only the part that needs judgement.

A jig is a template plus the schema of its spec, for one repeated shape.
A repository keeps its jigs in `.tehas/jigs/`. This program applies them:
same spec, same jig, same version, same bytes. Generated files are marked
and checked for drift in CI.

Languages: Rust, TypeScript and JavaScript, Python, Bash.

Status: a private prototype. Nothing is built yet. The owner's
decision (2026-12-14) is to start using jigs in v2.2; the plan is
[docs/plans/2026-12-14-plan.md](docs/plans/2026-12-14-plan.md). Until
the 2.2 work starts, everything happens here, against fixtures; then
only on the lanes the programme manager names.

## Use

```
cargo build --release
tehas-jig list                      # the repository's jigs
tehas-jig show fuzz-target          # its spec fields and an example
tehas-jig new fuzz-target --set name=page_css --set crate=tehas_core
tehas-jig apply                     # render every committed spec again
tehas-jig check                     # for CI: drift, hand edits, orphans
```

A repository lists its jigs in `.tehas/jigs/jigs.toml`; each jig is a
folder beside it with `jig.toml`, `spec.schema.toml` and `templates/`.
`jigs/` here holds the reference jigs; `fixtures/` holds copies of real
files the tests adopt.

Where the parts live: the program here; shared jigs and codemods in
tehas-standard (`stdN/jigs/`, `stdN/codemods/`); each repository's own
jigs, specs and lock in its `.tehas/jigs/`.

Background: tehas-docs `wiki/decisions/ports-from-a-spec.md`.

## License

Apache-2.0. See `LICENSE` and `NOTICE`. The repository is private: the
licence does not make it public.
