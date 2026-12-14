"""Set up jigs in a repository, for its adoption pull request (2.2 start, S3
and S4 of docs/2.2-start.md). Standard library only.

python3 -I tools/adopt/adopt.py <repository> <jig>... [--fuzz]

Copies each named jig from this repository's jigs/ into
<repository>/.tehas/jigs/ and lists it in jigs.toml (source "own", specs in
.tehas/jigs/specs/<jig>). With --fuzz, also adopts the repository's cargo-fuzz
targets: one spec per target in fuzz/specs/ (crate, doc, name, read from the
target), and the [[bin]] list of fuzz/Cargo.toml replaced by the region's
anchors. Then run `tehas-jig apply` and `tehas-jig check` in the repository.
Refuses a repository that already has .tehas/jigs/.
"""

import json
import re
import shutil
import sys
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
    if len(args) < 2 or any(a not in ("--fuzz",) for a in argv if a.startswith("--")):
        print(__doc__.strip(), file=sys.stderr)
        return 2
    repo, jigs = Path(args[0]), args[1:]
    root = repo / ".tehas" / "jigs"
    if root.exists():
        print(f"{root}: exists; this is for a first adoption", file=sys.stderr)
        return 1
    if "--fuzz" in argv and "fuzz-target" not in jigs:
        jigs.append("fuzz-target")
    lines = []
    for j in jigs:
        src = HERE / "jigs" / j
        if not src.is_dir():
            print(f"no jig {j} in {HERE / 'jigs'}", file=sys.stderr)
            return 1
        shutil.copytree(src, root / j)
        specs = "fuzz/specs" if j == "fuzz-target" else f".tehas/jigs/specs/{j}"
        lines.append(f"[jigs.{j}]\nsource = \"own\"\nspecs = \"{specs}\"\n")
    (root / "jigs.toml").write_text("\n".join(lines))
    if "--fuzz" in argv:
        print(f"fuzz: {fuzz(repo)} specs written")
    print("now: tehas-jig apply && tehas-jig check")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
