"""Output tokens spent writing each shape, from Claude Code transcripts.
python3 -I tokens.py <dir with *.jsonl.gz>
A message's output tokens are split evenly over its Write/Edit/MultiEdit
tool uses; each use is classed by the path it writes."""
import collections, glob, gzip, json, os, re, sys
SHAPES=[
 ("changelog fragment", r"/changelog\.d/[^/]+\.md$"),
 ("shell test", r"/test/[^/]+_test\.sh$"),
 ("JS test", r"/test/[^/]+_test\.mjs$"),
 ("laws file", r"laws[^/]*\.rs$|/laws/[^/]+\.rs$"),
 ("fake", r"/fake[^/]*\.rs$|/fake/[^/]+\.rs$"),
 ("Rust test file", r"/tests/.*\.rs$|/tests?\.rs$"),
 ("api schema (C2)", r"/api/.*\.schema\.json$"),
 ("api/recorded sample", r"/api/.*\.json$|/(recorded|samples?)/.*\.json$"),
 ("surface/frozen list (C3)", r"/api/(surface|frozen)-[^/]*\.txt$"),
 ("architecture.toml", r"/\.tehas/architecture\.toml$|/architecture\.toml$"),
 ("Cargo.toml", r"/Cargo\.toml$"),
 ("program main.rs (C10)", r"/src/main\.rs$|/src/bin/[^/]+\.rs$"),
 ("port/adapter code", r"/ports?/[^/]+\.rs$|/adapter[^/]*/.*\.rs$|/cross[^/]*\.rs$"),
 ("CHANGELOG.md / release notes", r"CHANGELOG\.md$|release-notes|/notes/.*\.md$"),
 ("dated record / plan / spec", r"/docs/.*20\d\d-\d\d-\d\d-[^/]*\.md$"),
 ("other Rust", r"\.rs$"),
 ("other JS/TS", r"\.(m?js|ts|tsx)$"),
 ("other Python", r"\.py$"),
 ("other Bash", r"\.sh$"),
 ("other markdown", r"\.md$"),
 ("other", r"."),
]
tok=collections.Counter(); n=collections.Counter(); total=0; seen=set(); files=0
for f in glob.glob(os.path.join(sys.argv[1],"**","*.jsonl.gz"),recursive=True):
    files+=1
    try: fh=gzip.open(f,"rt",errors="replace")
    except OSError: continue
    for line in fh:
        try: o=json.loads(line)
        except Exception: continue
        m=o.get("message")
        if not isinstance(m,dict) or m.get("role")!="assistant": continue
        mid=m.get("id") or o.get("uuid")
        u=m.get("usage") or {}
        out=u.get("output_tokens") or 0
        if mid not in seen:
            seen.add(mid); total+=out
        uses=[c for c in (m.get("content") or []) if isinstance(c,dict) and c.get("type")=="tool_use" and c.get("name") in ("Write","Edit","MultiEdit")]
        for c in uses:
            key=(mid,c.get("id"))
            if key in seen: continue
            seen.add(key)
            p=(c.get("input") or {}).get("file_path","")
            for name,rx in SHAPES:
                if re.search(rx,p):
                    tok[name]+=out/max(len(uses),1); n[name]+=1; break
w=sum(tok.values())
print(f"transcripts {files}; assistant output tokens {total:,}; on Write/Edit {w:,.0f} ({w/max(total,1):.0%})")
for name,_ in SHAPES:
    if n[name]: print(f"{name}\t{n[name]}\t{tok[name]:,.0f}\t{tok[name]/max(w,1):.1%}\t{tok[name]/n[name]:,.0f}")
