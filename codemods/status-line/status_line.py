#!/usr/bin/env python3
"""Status lines on dated records (tehas-standard std5 repository §2.3).

A plan or a spec in docs/plans/ or docs/specs/ carries `Status: <word>` in
its first lines, the word one of draft, accepted, building, built,
superseded, withdrawn; a decision record in docs/adr/ keeps MADR 4.0's
proposed, rejected, accepted, deprecated, superseded. A word may be
followed by a date and a short note.

    status_line.py check [<repo>]       list each record that has no such line
    status_line.py fix [<repo>] [--set <path>=<word>]...
                                        rewrite the lines whose word is known

`fix` changes only the form of a line whose status it can read with
certainty: `**Status**: Draft 2026-11-21` becomes `Status: draft 2026-11-21`,
and `Date: 2026-11-09. Status: accepted` becomes two lines. A record with no
status, or a word it does not know, is listed for a person, who names the
word with --set; the codemod never guesses what a record's status is.
Standard library only. Exit 0 done, 1 records left to decide, 2 wrong usage.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

PROGRAM = "status_line.py"
HEAD = 15  # "in its first lines"

WORDS = {
    "plan": ["draft", "accepted", "building", "built", "superseded", "withdrawn"],
    "adr": ["proposed", "rejected", "accepted", "deprecated", "superseded"],
}
WORDS["spec"] = WORDS["plan"]

# Words seen in our records, read as the standard's word. Only meanings
# that are the same: "agreed" is accepted, "implemented" is built.
# "parked", "floating", "deferred" and the like are left to a person.
SAME = {
    "plan": {
        "draft": "draft", "proposed": "draft", "agreed": "accepted",
        "accepted": "accepted", "approved": "accepted", "building": "building",
        "built": "built", "implemented": "built", "superseded": "superseded",
        "withdrawn": "withdrawn",
    },
    "adr": {
        "proposed": "proposed", "rejected": "rejected", "accepted": "accepted",
        "deprecated": "deprecated", "superseded": "superseded",
    },
}
SAME["spec"] = SAME["plan"]

# One status in a line: `**Status**: x`, `**Status:** x`, `Status: x`,
# alone or after other sentences (`Date: 2026-11-09. Status: x`).
FORM = re.compile(r"(?P<pre>.*?)(?:\*\*Status\*\*:|\*\*Status:\*\*|(?<![\w*])Status:)\s*(?P<rest>.*)$")
GOOD = re.compile(r"^Status: (?P<word>[a-z]+)(?:\s.*)?$")


def kind_of(rel: str) -> str | None:
    parts = rel.split("/")
    if len(parts) != 3 or parts[0] != "docs" or not parts[2].endswith(".md"):
        return None
    return {"plans": "plan", "specs": "spec", "adr": "adr"}.get(parts[1])


def records(root: Path) -> list[str]:
    out = []
    for sub in ("plans", "specs", "adr"):
        d = root / "docs" / sub
        if d.is_dir():
            out += [f"docs/{sub}/{p.name}" for p in d.iterdir() if p.is_file() and p.suffix == ".md"]
    return sorted(out)


def read_word(raw: str, kind: str) -> str | None:
    """The standard's word for a status text, when it is certain."""
    m = re.match(r"[*_]*([A-Za-z]+)", raw)
    if not m:
        return None
    return SAME[kind].get(m.group(1).lower())


def plan_fix(text: str, kind: str, given: str | None) -> tuple[str | None, str]:
    """(new text or None, why). None with a why: left for a person."""
    lines = text.split("\n")
    for i, line in enumerate(lines[:HEAD]):
        g = GOOD.match(line)
        if g and g.group("word") in WORDS[kind]:
            if given and given != g.group("word"):
                return None, f"has `Status: {g.group('word')}`; --set {given} changes a status, which is a person's edit"
            return text, "ok"
        m = FORM.match(line)
        if not m:
            continue
        rest = m.group("rest").strip()
        word = given or read_word(rest, kind)
        if word is None:
            return None, f"line {i + 1}: the word in {line.strip()!r} is not one of {', '.join(WORDS[kind])}; name it with --set"
        if word not in WORDS[kind]:
            return None, f"--set {word}: not one of {', '.join(WORDS[kind])}"
        tail = re.sub(r"^[*_]*[A-Za-z]+[*_]*", "", rest)
        tail = tail.lstrip(" ")
        if tail and tail[0] not in ",.;:":
            tail = " " + tail
        new = f"Status: {word}{tail}".rstrip()
        pre = m.group("pre").rstrip()
        if pre.endswith("."):
            lines[i : i + 1] = [pre, new]
        elif pre:
            return None, f"line {i + 1}: a status inside a sentence, {line.strip()!r}; move it to a line of its own"
        else:
            lines[i] = new
        return "\n".join(lines), "fixed"
    if given is None:
        return None, "no status line; name its word with --set"
    if given not in WORDS[kind]:
        return None, f"--set {given}: not one of {', '.join(WORDS[kind])}"
    at = 0
    if lines and lines[0].startswith("# "):
        at = 1
        while at < len(lines) and lines[at].strip() == "":
            at += 1
    lines[at:at] = [f"Status: {given}", ""]
    if at > 0 and lines[at - 1].strip() != "":
        lines.insert(at, "")
    return "\n".join(lines), "added"


def usage(msg: str) -> int:
    print(f"{PROGRAM}: {msg}", file=sys.stderr)
    print(f"usage: {PROGRAM} check|fix [<repo>] [--set <path>=<word>]...", file=sys.stderr)
    return 2


def main(argv: list[str]) -> int:
    if argv in (["-h"], ["--help"], ["help"]):
        print(f"usage: {PROGRAM} check|fix [<repo>] [--set <path>=<word>]...\n\n{__doc__.strip()}")
        return 0
    if not argv or argv[0] not in ("check", "fix"):
        return usage("give check or fix" if not argv else f"unknown command {argv[0]}")
    cmd, rest = argv[0], argv[1:]
    root, sets = Path("."), {}
    i = 0
    while i < len(rest):
        a = rest[i]
        if a == "--set" and i + 1 < len(rest) and "=" in rest[i + 1]:
            p, w = rest[i + 1].split("=", 1)
            sets[p] = w
            i += 2
        elif a.startswith("-"):
            return usage(f"unknown flag {a}")
        else:
            root = Path(a)
            i += 1
    left = 0
    for rel in records(root):
        kind = kind_of(rel)
        path = root / rel
        text = path.read_text(encoding="utf-8")
        new, why = plan_fix(text, kind, sets.pop(rel, None))
        if new is None:
            left += 1
            print(f"{rel}: {why}")
        elif new != text:
            if cmd == "fix":
                path.write_text(new, encoding="utf-8")
                print(f"{rel}: {why}")
            else:
                left += 1
                print(f"{rel}: its status line has another form; `fix` rewrites it")
    for p in sets:
        print(f"{PROGRAM}: --set {p}: not a record in docs/plans, docs/specs or docs/adr", file=sys.stderr)
        left += 1
    return 1 if left else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
