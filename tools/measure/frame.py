"""Print the frame lines of one group: python3 -I frame.py <repo> <glob-regex> [share]"""
import collections, os, re, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
repo, rx = sys.argv[1], re.compile(sys.argv[2])
share = float(sys.argv[3]) if len(sys.argv) > 3 else 0.5
files = [p for p in subprocess.run(["git","-C",repo,"ls-files"],capture_output=True,text=True).stdout.split("\n") if rx.search(p)]
TRIV = re.compile(r"^[\s{}()\[\];,.]*$|^(//|#|\*|/\*)\s*$")
def norm(s, stem):
    s=s.strip()
    for n in sorted({stem, stem.replace('-','_'), ''.join(w.capitalize() for w in re.split('[-_]',stem))}, key=len, reverse=True):
        if len(n)>2: s=s.replace(n,"NAME")
    s=re.sub(r'"[^"]*"','"S"',s); s=re.sub(r"\d+","0",s); return s
c=collections.Counter(); n=0; tot=0; per=[]
for p in files:
    stem=re.sub(r"(_test|_laws|\.test|\.schema)$","",os.path.splitext(os.path.basename(p))[0])
    L=[norm(x,stem) for x in open(os.path.join(repo,p),errors="replace").read().split("\n")]
    L=[x for x in L if x and not TRIV.match(x)]
    tot+=len(L); per.append(L); c.update(set(L)); n+=1
need=max(2,int(share*n+0.999))
fr={l for l,k in c.items() if k>=need}
fl=sum(sum(1 for x in L if x in fr) for L in per)
print(f"files {n}, nontrivial lines {tot}, frame lines/file {fl/max(n,1):.1f}, share {fl/max(tot,1):.2f}")
for l,k in c.most_common(25):
    if k>=need: print(f"{k:4d}  {l[:110]}")
