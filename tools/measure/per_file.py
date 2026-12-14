"""Output tokens per file of a shape: every Write/Edit to one path summed
(a message's tokens split evenly over its writes). Prints, per shape, the
files, and the median and 75th percentile tokens per file.
python3 -I per_file.py <dir with *.jsonl.gz>"""
import collections, glob, gzip, json, os, re, sys, statistics
SHAPES = [
    ("api schema (contract)", r"/api/[^/]+\.schema\.json$"),
    ("api sample (contract)", r"/api/[^/]+\.[a-z0-9-]+\.json$"),
    ("dated plan/spec (record)", r"/docs/(plans|specs)/20\d\d-\d\d-\d\d-[^/]*\.md$"),
    ("fuzz target", r"/fuzz/fuzz_targets/[^/]+\.rs$"),
    ("program main.rs (binary)", r"/src/main\.rs$|/src/bin/[^/]+\.rs$"),
    ("features record (feature)", r"/features\.(toml|rs)$"),
]
per = collections.defaultdict(float); seen = set()
for f in glob.glob(os.path.join(sys.argv[1], "**", "*.jsonl.gz"), recursive=True):
    try:
        fh = gzip.open(f, "rt", errors="replace")
        lines = list(fh)
    except (OSError, EOFError):
        continue
    for line in lines:
        try: o = json.loads(line)
        except Exception: continue
        m = o.get("message")
        if not isinstance(m, dict) or m.get("role") != "assistant": continue
        mid = m.get("id") or o.get("uuid")
        out = (m.get("usage") or {}).get("output_tokens") or 0
        uses = [c for c in (m.get("content") or []) if isinstance(c, dict) and c.get("type") == "tool_use" and c.get("name") in ("Write", "Edit", "MultiEdit")]
        for c in uses:
            key = (mid, c.get("id"))
            if key in seen: continue
            seen.add(key)
            p = (c.get("input") or {}).get("file_path", "")
            for name, rx in SHAPES:
                if re.search(rx, p):
                    # one file = its path below the repository's checkout
                    per[(name, re.sub(r"^.*?/(api|docs|fuzz|console|crates|src|tools|host|\.tehas)/", r"\1/", p))] += out / max(len(uses), 1)
                    break
by = collections.defaultdict(list)
for (name, _), t in per.items(): by[name].append(t)
for name, _ in SHAPES:
    v = sorted(by[name])
    if v:
        q75 = v[int(len(v) * 0.75)] if len(v) > 1 else v[0]
        print(f"{name}\t{len(v)} files\tmedian {statistics.median(v):,.0f}\tp75 {q75:,.0f}\ttotal {sum(v):,.0f}")
