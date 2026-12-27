# tehas-jig

Jigs: deterministic generators that coding agents run for the shapes our
repositories repeat (a route, a binary, a test script, a check, a fuzz
target), so an agent writes only the part that needs judgement.

A jig is a template plus the schema of its spec, for one repeated shape.
A repository keeps its jigs in `.tehas/jigs/`. This program applies them:
same spec, same jig, same version, same bytes. Generated files are marked
and checked for drift in CI.

Languages: Rust, TypeScript and JavaScript, Python, Bash.

Status: public, released as v0.1.0 to v0.4.0. The program and seven jigs are
built and tested here, against fixtures: `binary` (std5 C10), `contract`
(C2), `feature` (C11), `record` (repository §2.3), `fuzz-target` and
`port` (a Rust port's trait, its `Faulty` wrapper and its laws), and
`jig`, which writes a new jig of a repository's own, with the
`status-line` and `rename` codemods. The owner's decision (2026-12-14): jigs are a
headline of tehas v2.2, set up before 2.2 starts. Since 2026-12-15 they
are groundwork of v2.3, which pilots `contract`, `feature` and `binary`. The plan is
[docs/plans/2026-12-14-plan.md](docs/plans/2026-12-14-plan.md), and what
2.2 starts with is [docs/2.2-start.md](docs/2.2-start.md).

## Use

```
cargo install --locked --git https://github.com/tehas-app/tehas-jig --tag v0.4.0 tehas-jig
tehas-jig list                      # the repository's jigs
tehas-jig show fuzz-target          # its spec fields and an example
tehas-jig new fuzz-target --set name=page_css --set crate=tehas_core
tehas-jig apply                     # render every committed spec again
tehas-jig check                     # for CI: drift, hand edits, orphans
tehas-jig update fuzz-target        # after copying in its next version: apply, merge scaffolds
tehas-jig skill                     # the skill file for coding agents
```

Three kinds of output: *generated* (marked, never edited), *scaffold*
(written once, then the author's; `update` merges a jig's next version
into it) and *region* (a block between
`@jig:begin` and `@jig:end` in a hand-written file, from all of a jig's
specs). This repository keeps its own command line's C10 test with the
`binary` jig (`.tehas/jigs/`), and its tests run its own `check`.

A repository lists its jigs in `.tehas/jigs/jigs.toml` (`source`, and
`specs`, the folder of a jig's specs, `.tehas/jigs/specs/<jig>` if left
out); each jig is a folder beside it with `jig.toml`, `spec.schema.toml` and `templates/`.
`jigs/` here holds the reference jigs; `fixtures/` holds copies of real
files the tests adopt; `codemods/` holds codemods with their tests;
`tools/measure/` the scripts behind `docs/measure/`.

Where the parts live (tehas-standard std5 repository.md §10): the program
here; the standard's jigs in tehas-standard `std5/jigs/`, with
`program.toml` naming the tehas-jig they need; a project repository's
`.tehas/jigs/jigs.toml` names each one with `source = "std5"`. A follower
of the line keeps no copy (each run reads the jig at the line's latest
stamp, through the cache the architecture script keeps); a frozen
repository vendors the jigs it names, pinned in `.tehas/tehas.toml`
`[sha256]` by the standard's `tools/dot_tehas.py sync`. A repository's
own jigs (`source = "own"`), its specs, the lock and the outputs are
committed in the repository.

## License

Apache-2.0. See `LICENSE` and `NOTICE`.
