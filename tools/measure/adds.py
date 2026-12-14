"""Files added per shape over a repository's history.
python3 -I adds.py <repo>  -> per shape: files added, in commits, lines at add, since 2026-11-15 count"""
import collections, re, subprocess, sys
repo=sys.argv[1]
SHAPES=[
 ("shell test (test/*_test.sh)", r"^test/[^/]+_test\.sh$"),
 ("JS test (test/*_test.mjs)", r"^test/[^/]+_test\.mjs$"),
 ("Rust integration test file", r"^(console|crates)/[^/]+/tests/.*\.rs$"),
 ("laws file", r"laws.*\.rs$|_laws\.rs$"),
 ("fake file", r"(^|/)fake[^/]*\.rs$|/fake/.*\.rs$"),
 ("api schema (C2)", r"^api/.*\.schema\.json$"),
 ("api sample (C2)", r"^api/.*(?<!schema)\.json$"),
 ("recorded sample (R7)", r"(recorded|samples)/.*\.json$"),
 ("program main.rs (C10)", r"src/main\.rs$|src/bin/[^/]+\.rs$"),
 ("crate Cargo.toml", r"^(console|crates)/[^/]+/Cargo\.toml$"),
 ("fuzz target", r"^fuzz/fuzz_targets/.*\.rs$"),
 ("changelog fragment", r"^changelog\.d/.*\.md$"),
 ("dated record (repo 2.3)", r"^docs/.*/20\d\d-\d\d-\d\d-[^/]*\.md$"),
 ("oracle scenario (R15)", r"^prototype/oracle/.*"),
 ("port module", r"/ports?/[^/]+\.rs$"),
 ("web route module", r"/(web|routes?)/[^/]+\.rs$"),
]
out=subprocess.run(["git","-C",repo,"log","--no-merges","--diff-filter=A","--numstat","--format=@%h %cs"],capture_output=True,text=True).stdout
stat=collections.defaultdict(lambda:[0,set(),0,0])
c=None; d=None
for line in out.split("\n"):
    if line.startswith("@"):
        c,d=line[1:].split(); continue
    parts=line.split("\t")
    if len(parts)!=3: continue
    a,_,p=parts
    for name,rx in SHAPES:
        if re.search(rx,p):
            s=stat[name]; s[0]+=1; s[1].add(c); s[2]+=int(a) if a.isdigit() else 0
            if d>="2026-11-15": s[3]+=1
            break
for name,_ in SHAPES:
    s=stat[name]
    if s[0]: print(f"{name}\t{s[0]}\t{len(s[1])}\t{s[2]}\t{s[2]//max(s[0],1)}\t{s[3]}")
