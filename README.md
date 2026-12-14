# tehas-jig

Jigs: deterministic generators that coding agents run for the shapes our
repositories repeat (a route, a binary, a test script, a check, a fuzz
target), so an agent writes only the part that needs judgement.

A jig is a template plus the schema of its spec, for one repeated shape.
A repository keeps its jigs in `.tehas/jig/`. This program applies them:
same spec, same jig, same version, same bytes. Generated files are marked
and checked for drift in CI.

Languages: Rust, TypeScript and JavaScript, Python, Bash.

Status: a private prototype. Nothing is built yet. The plan is
[docs/plans/2026-12-14-plan.md](docs/plans/2026-12-14-plan.md). No
product repository uses this until the programme manager rules.

Background: tehas-docs `wiki/decisions/ports-from-a-spec.md`.
