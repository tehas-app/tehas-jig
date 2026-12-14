"""Set up jigs in a repository, for its adoption pull request (2.2 start, S3
and S4 of docs/2.2-start.md). Standard library only.

python3 -I tools/adopt/adopt.py <repository> <jig>... [--fuzz] [--own]

Lists each named jig in <repository>/.tehas/jigs/jigs.toml as the
standard's (repository.md §10): `source` is the line .tehas/tehas.toml
follows, such as "std5", and nothing is copied: a follower reads the jig
at the line's latest stamp, and a frozen repository vendors it with the
standard's `dot_tehas.py sync`. With --fuzz, also adopts the repository's
cargo-fuzz targets with the `fuzz-target` jig, which is the repository's
own (copied from this repository's jigs/, source "own"): one spec per
target in fuzz/specs/ (crate, doc, name, read from the target), and the
[[bin]] list of fuzz/Cargo.toml replaced by the region's anchors. Then run
`tehas-jig apply` and `tehas-jig check` in the repository. Refuses a
repository that already has .tehas/jigs/.

With --own, every named jig is copied from this repository's jigs/ into
.tehas/jigs/<jig> with source "own", and .tehas/tehas.toml is not read:
for a repository on a line whose standard has no jigs (std4), which takes
the program and its jigs as tooling without the rules they serve.
"""

import json
import re
import shutil
import sys
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parents[2]


def q(s):
    return json.dumps(s, ensure_ascii=False)


def fuzz(repo):
    targets = repo / "fuzz" / "fuzz_targets"
    specs = repo / "fuzz" / "specs"
    specs.mkdir(parents=True)
    for f in sorted(targets.glob("*.rs")):
        text = f.read_text()
        name = f.stem
        doc = [(l[4:] if l.startswith("//! ") else "") for l in text.split("\n") if l.startswith("//!")]
        m = re.search(r"(\w+)::fuzz::" + re.escape(name) + r"\(data\)", text)
        if not m:
            sys.exit(f"{f}: not a thin target over <crate>::fuzz::{name}(data); leave it out or adopt it by hand")
        (specs / f"{name}.toml").write_text(
            f"crate = {q(m.group(1))}\ndoc = [{', '.join(q(d) for d in doc)}]\nname = {q(name)}\n"
        )
    cargo = repo / "fuzz" / "Cargo.toml"
    c = cargo.read_text()
    first, last = c.index("[[bin]]"), c.rfind("[[bin]]")
    end = c.find("\n\n", last)
    end = len(c) if end < 0 else end
    anchors = (
        "# @jig:begin fuzz-targets (tehas-jig apply writes this block from fuzz/specs; do not edit inside)\n"
        "# @jig:end fuzz-targets"
    )
    cargo.write_text(c[:first] + anchors + c[end:])
    return len(list(specs.glob("*.toml")))


def main(argv):
    args = [a for a in argv if not a.startswith("--")]
    if len(args) < 2 or any(a not in ("--fuzz", "--own") for a in argv if a.startswith("--")):
        print(__doc__.strip(), file=sys.stderr)
        return 2
    repo, jigs = Path(args[0]), args[1:]
    root = repo / ".tehas" / "jigs"
    if root.exists():
        print(f"{root}: exists; this is for a first adoption", file=sys.stderr)
        return 1
    own = "--own" in argv
    for j in jigs:
        if not (HERE / "jigs" / j / "jig.toml").is_file():
            print(f"{j}: no such jig in {HERE / 'jigs'}", file=sys.stderr)
            return 1
    if own:
        line = "own"
    else:
        pointer = repo / ".tehas" / "tehas.toml"
        if not pointer.is_file():
            print(f"{pointer}: missing; the standard's jigs come from the line it follows (or use --own)", file=sys.stderr)
            return 1
        line = tomllib.loads(pointer.read_text()).get("standard", {}).get("version", "")
    lines = []
    for j in jigs:
        if j == "fuzz-target":
            continue
        if own:
            shutil.copytree(HERE / "jigs" / j, root / j)
        lines.append(f"[jigs.{j}]\nsource = \"{line}\"\n")
    if "--fuzz" in argv:
        shutil.copytree(HERE / "jigs" / "fuzz-target", root / "fuzz-target")
        lines.append("[jigs.fuzz-target]\nsource = \"own\"\nspecs = \"fuzz/specs\"\n")
    if "jig" in jigs:
        lines.append("# The repository's own jigs, written by `tehas-jig new jig`.\n"
                     "# @jig:begin jigs\n# @jig:end jigs\n")
    root.mkdir(parents=True, exist_ok=True)
    (root / "jigs.toml").write_text("\n".join(lines))
    if "--fuzz" in argv:
        print(f"fuzz: {fuzz(repo)} specs written")
    print("now: tehas-jig apply && tehas-jig check")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
