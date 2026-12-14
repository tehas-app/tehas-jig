"""Find groups of similar files in a git repository and estimate the
share of each file that is frame (lines most of the group shares).

Usage: python3 -I groups.py <repo> [min_group]
Prints TSV: group, files, total_lines, frame_lines_per_file, frame_share,
 example.
A line is normalised: stripped, the file's own stem (snake, kebab, pascal)
replaced by NAME, digits by 0, string literal bodies by S. A frame line is
a normalised, non-blank line present in at least 70% of the group's files.
"""
import collections
import os
import re
import subprocess
import sys

repo = sys.argv[1]
min_group = int(sys.argv[2]) if len(sys.argv) > 2 else 3
files = subprocess.run(["git", "-C", repo, "ls-files"], capture_output=True,
                       text=True, check=True).stdout.split("\n")
EXT = {".rs", ".ts", ".tsx", ".js", ".mjs", ".py", ".sh", ".md", ".toml",
       ".json", ".yaml", ".yml", ".wit", ".txt", ".html", ".css"}
SKIP = re.compile(r"(^|/)(vendor|node_modules|corpora|target|dist)/|"
                  r"Cargo\.lock|package-lock|\.min\.")


def key(path):
    d, f = os.path.split(path)
    stem, ext = os.path.splitext(f)
    # a suffix like _test, .test, -spec is part of the shape
    m = re.search(r"([._-](test|spec|laws|fake|schema|sample|records))$", stem)
    suf = m.group(1) if m else ""
    # collapse a crate name or numbered folder into *
    d = re.sub(r"^(console|crates)/[^/]+", r"\1/*", d)
    d = re.sub(r"/v\d+(\.\d+)*", "/vN", d)
    return f"{d}/*{suf}{ext}", stem


def variants(stem):
    base = re.sub(r"([._-](test|spec|laws|fake|schema|sample|records))$", "",
                  stem)
    words = re.split(r"[-_.]", base)
    out = {base, "_".join(words), "-".join(words),
           "".join(w.capitalize() for w in words)}
    return sorted((v for v in out if len(v) > 2), key=len, reverse=True)


def norm(line, names):
    s = line.strip()
    for n in names:
        s = s.replace(n, "NAME")
    s = re.sub(r'"[^"]*"', '"S"', s)
    s = re.sub(r"'[^']*'", "'S'", s)
    s = re.sub(r"\d+", "0", s)
    return s


groups = collections.defaultdict(list)
for p in files:
    if not p or SKIP.search(p):
        continue
    if os.path.splitext(p)[1] not in EXT:
        continue
    k, stem = key(p)
    groups[k].append((p, stem))

for k, members in sorted(groups.items()):
    if len(members) < min_group:
        continue
    sets, total = [], 0
    for p, stem in members:
        try:
            text = open(os.path.join(repo, p), errors="replace").read()
        except OSError:
            continue
        lines = [norm(x, variants(stem)) for x in text.split("\n")]
        lines = [x for x in lines if x]
        total += len(lines)
        sets.append((p, lines))
    if not sets:
        continue
    count = collections.Counter()
    for _, lines in sets:
        count.update(set(lines))
    need = max(2, int(0.7 * len(sets) + 0.999))
    frame = {l for l, c in count.items() if c >= need}
    per_file = [sum(1 for x in lines if x in frame) for _, lines in sets]
    fl = sum(per_file)
    share = fl / total if total else 0
    print(f"{k}\t{len(sets)}\t{total}\t{fl / len(sets):.1f}\t{share:.2f}\t"
          f"{sets[0][0]}")
