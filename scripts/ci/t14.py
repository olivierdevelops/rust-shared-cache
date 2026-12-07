#!/usr/bin/env python3
"""PROP-2026-0017 T-14 on a CI runner (macOS or Windows; also runs on Linux).

For fd, bat and ripgrep (the corpus versions of TEST-2026-0018), stock Cargo and rust-shared-cache each:
build cold into target dir t1, rebuild after `cargo clean`, build into a second target dir t2 (a new
location); then the disk the two target dirs (and, for the cache, the cache) take. Repeated --repeats
times, each repeat with an empty cache. A final pass with RUST_CACHE_VERIFY=1 compiles every hit as well
and counts "CACHE DIVERGENCE" lines (must be 0).

Disk is given two ways: inode-deduplicated allocated size (hard links counted once; APFS clones and
NTFS copies counted in full) and the drop in the volume's free space while the pass ran (sees clones,
noisy on a shared runner).

Usage: t14.py --bin <dir with rust-cache-rustc> --work <scratch dir> [--repeats 3] [--projects fd,bat,ripgrep]
Writes one JSON object per measurement to stdout and a Markdown summary to $GITHUB_STEP_SUMMARY if set.
Exits 1 if a build fails, a divergence is reported, or a rebuild after `cargo clean` has no hit.
"""
import argparse, json, os, re, shutil, stat, subprocess, sys, time

PROJECTS = {
    "fd": ("https://github.com/sharkdp/fd", "v10.5.2"),
    "bat": ("https://github.com/sharkdp/bat", "v0.26.1"),
    "ripgrep": ("https://github.com/BurntSushi/ripgrep", "15.0.0"),
}
EXE = ".exe" if os.name == "nt" else ""

ap = argparse.ArgumentParser()
ap.add_argument("--bin", required=True)
ap.add_argument("--work", required=True)
ap.add_argument("--repeats", type=int, default=3)
ap.add_argument("--projects", default="fd,bat,ripgrep")
a = ap.parse_args()
WRAPPER = os.path.join(os.path.abspath(a.bin), "rust-cache-rustc" + EXE)
WORK = os.path.abspath(a.work)
names = a.projects.split(",")
failed = False
rows = []


def emit(**kw):
    rows.append(kw)
    print(json.dumps(kw), flush=True)


def onerror(func, path, _):
    os.chmod(path, stat.S_IWRITE)
    func(path)


def rmtree(p):
    if os.path.exists(p):
        shutil.rmtree(p, onerror=onerror)


def disk_bytes(*paths):
    seen, total = set(), 0
    for root in paths:
        for d, _, files in os.walk(root):
            for f in files:
                try:
                    s = os.lstat(os.path.join(d, f))
                except OSError:
                    continue
                key = (s.st_dev, s.st_ino)
                if s.st_ino and key in seen:
                    continue
                seen.add(key)
                total += getattr(s, "st_blocks", 0) * 512 or s.st_size
    return total


def free_bytes():
    return shutil.disk_usage(WORK).free


def fetch(name):
    url, tag = PROJECTS[name]
    src = os.path.join(WORK, "src", name)
    if not os.path.isdir(src):
        subprocess.run(["git", "clone", "-q", "--depth", "1", "--branch", tag, url, src], check=True)
        subprocess.run(["cargo", "fetch", "--locked"], cwd=src, check=True)
    return src


def build(src, target, env, clean=False):
    e = dict(os.environ, CARGO_TARGET_DIR=target, CARGO_TERM_COLOR="never", **env)
    if clean:
        subprocess.run(["cargo", "clean", "-q"], cwd=src, env=e, capture_output=True)
    t0 = time.monotonic()
    p = subprocess.run(["cargo", "build", "--locked", "--offline"], cwd=src, env=e,
                       capture_output=True, text=True, errors="replace")
    ms = round((time.monotonic() - t0) * 1000)
    if p.returncode != 0:
        print(p.stderr[-3000:], file=sys.stderr, flush=True)
    return {
        "exit": p.returncode, "ms": ms,
        "hits": len(re.findall(r"rust-cache-rustc: hit ", p.stderr)),
        "misses": len(re.findall(r"rust-cache-rustc: miss ", p.stderr)),
        "uncacheable": dict(_count(re.findall(r"rust-cache-rustc: uncacheable \(([^)]*)\)", p.stderr))),
        "divergences": len(re.findall(r"CACHE DIVERGENCE", p.stderr)),
    }


def _count(xs):
    out = {}
    for x in xs:
        out[x] = out.get(x, 0) + 1
    return sorted(out.items(), key=lambda kv: -kv[1])


def one_pass(name, src, tool, rep, verify=False):
    global failed
    base = os.path.join(WORK, "run")
    rmtree(base)
    os.makedirs(base)
    env = {"RUSTC_WRAPPER": ""}
    if tool == "cache":
        env = {"RUSTC_WRAPPER": WRAPPER, "XDG_CACHE_HOME": os.path.join(base, "cache"),
               "RUST_CACHE_VERBOSE": "1", "RUST_CACHE_NO_AUTO_GC": "1"}
        if verify:
            env["RUST_CACHE_VERIFY"] = "1"
    free0 = free_bytes()
    t1, t2 = os.path.join(base, "t1"), os.path.join(base, "t2")
    for situation, target, clean in (("cold", t1, False), ("clean", t1, True), ("moved", t2, False)):
        r = build(src, target, env, clean)
        emit(project=name, tool=tool + ("-verify" if verify else ""), repeat=rep, situation=situation, **r)
        if r["exit"] != 0 or r["divergences"] > 0 or (tool == "cache" and situation == "clean" and r["hits"] == 0):
            failed = True
    if not verify:
        emit(project=name, tool=tool, repeat=rep, situation="disk",
             dedup_bytes=disk_bytes(t1, t2, os.path.join(base, "cache")),
             free_drop_bytes=free0 - free_bytes())
    rmtree(base)


def summary():
    def mean(xs):
        return sum(xs) / len(xs) if xs else 0

    lines = [f"### T-14 on {sys.platform} ({subprocess.run(['cargo', '--version'], capture_output=True, text=True).stdout.strip()})", "",
             "| Project | Situation | Stock | rust-shared-cache | Speed-up | Hits / misses |", "|---|---|---:|---:|---:|---|"]
    for name in names:
        for sit in ("cold", "clean", "moved"):
            s = [r["ms"] for r in rows if r["project"] == name and r["tool"] == "stock" and r["situation"] == sit]
            c = [r for r in rows if r["project"] == name and r["tool"] == "cache" and r["situation"] == sit]
            cm = mean([r["ms"] for r in c])
            hm = f'{mean([r["hits"] for r in c]):.0f} / {mean([r["misses"] for r in c]):.0f}'
            lines.append(f"| {name} | {sit} | {mean(s)/1000:.1f} s | {cm/1000:.1f} s | ×{mean(s)/cm:.2f} | {hm} |" if cm else f"| {name} | {sit} | | | | |")
        for tool in ("stock", "cache"):
            d = [r for r in rows if r["project"] == name and r["tool"] == tool and r["situation"] == "disk"]
            lines.append(f"| {name} | disk ({tool}) | dedup {mean([r['dedup_bytes'] for r in d])/2**30:.2f} GiB | free-space drop {mean([r['free_drop_bytes'] for r in d])/2**30:.2f} GiB | | |")
    v = [r for r in rows if r["tool"] == "cache-verify"]
    lines += ["", f"Verify pass: {sum(r['hits'] for r in v)} verified hits, {sum(r['divergences'] for r in v)} divergences."]
    text = "\n".join(lines)
    print(text)
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as f:
            f.write(text + "\n")


os.makedirs(WORK, exist_ok=True)
for name in names:
    src = fetch(name)
    for rep in range(1, a.repeats + 1):
        for tool in (("stock", "cache") if rep % 2 else ("cache", "stock")):
            one_pass(name, src, tool, rep)
    one_pass(name, src, "cache", 0, verify=True)
summary()
sys.exit(1 if failed else 0)
