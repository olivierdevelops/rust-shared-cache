#!/usr/bin/env python3
"""PROP-2026-0017 phase B experiments, run by the Windows CI job (and by hand on any Windows machine).

  E-03  Cargo reads a hand-written dep-info file with Windows paths: a dependency stays Fresh, a newer
        source rebuilds it, a changed env! value rebuilds it. One pass per path form: rustc's own file
        (control), absolute paths with backslashes (what render_dep_info writes, C-07), forward
        slashes, and the verbatim prefix \\\\?\\.
  E-04  NTFS hard links: how many names one file can have, and what replacing or removing a running
        program's file does.
  E-06  NTFS access times: the system setting and a probe (a read after setting the time to 2020).
  (E-05, locks, is the e2e test busy_profile_is_skipped.)

Prints one line per finding; exits 1 if E-03's backslash form (the one C-07 writes) fails.
Usage: windows-experiments.py <dir with cargo-shared-cache>
"""
import os, re, shutil, subprocess, sys, tempfile, time

BIN = os.path.abspath(sys.argv[1])
W = tempfile.mkdtemp(prefix="rsc-exp-")
rc = 0

WRAPPER_MAIN = r'''
use std::{env, fs, path::PathBuf, process::{exit, Command}};
fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let status = Command::new(&args[0]).args(&args[1..]).status().expect("rustc");
    if !status.success() { exit(status.code().unwrap_or(1)); }
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    if value("--crate-name").as_deref() != Some("e03dep") { return; }
    let mode = env::var("E03_MODE").unwrap_or_default();
    if mode == "rustc" { return; }
    let out_dir = PathBuf::from(value("--out-dir").unwrap());
    let extra = args.iter().find_map(|a| a.strip_prefix("extra-filename=")).unwrap_or("").to_string();
    let d = out_dir.join(format!("e03dep{extra}.d"));
    let original = fs::read_to_string(&d).unwrap();
    let (mut targets, mut sources, mut envs) = (vec![], vec![], vec![]);
    for line in original.lines() {
        if let Some(e) = line.strip_prefix("# env-dep:") { envs.push(e.to_string()); continue; }
        if line.is_empty() || line.starts_with('#') { continue; }
        if let Some((t, _)) = line.split_once(": ") { targets.push(t.to_string()); }
        else if let Some(s) = line.strip_suffix(':') { sources.push(s.to_string()); }
    }
    let form = |p: &String| -> String {
        let plain = p.replace("\\ ", " ");
        let abs = std::path::absolute(&plain).unwrap().to_string_lossy().to_string();
        let abs = abs.strip_prefix(r"\\?\").unwrap_or(&abs).to_string();
        let shaped = match mode.as_str() {
            "forward" => abs.replace('\\', "/"),
            "verbatim" => format!(r"\\?\{abs}"),
            _ => abs,
        };
        shaped.replace(' ', "\\ ")
    };
    let targets: Vec<String> = targets.iter().map(form).collect();
    let sources: Vec<String> = sources.iter().map(form).collect();
    let mut text = String::new();
    for t in &targets { text += &format!("{t}: {}\n", sources.join(" ")); }
    text.push('\n');
    for s in &sources { text += &format!("{s}:\n"); }
    if !envs.is_empty() { text.push('\n'); }
    for e in &envs { text += &format!("# env-dep:{e}\n"); }
    fs::write(&d, &text).unwrap();
    eprintln!("E03-FILE [{mode}] rustc wrote:\n{original}E03-FILE [{mode}] replaced with:\n{text}E03-FILE end");
}
'''


def run(cmd, cwd, env=None, check=False):
    p = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, errors="replace")
    if check and p.returncode != 0:
        print(p.stdout[-2000:], p.stderr[-4000:], sep="\n")
        raise SystemExit(f"failed: {cmd}")
    return p


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", newline="\n") as f:
        f.write(text)


def e03():
    global rc
    plain = dict(os.environ, RUSTC_WRAPPER="", CARGO_TERM_COLOR="never")
    wrap_dir = os.path.join(W, "e03wrap")
    write(os.path.join(wrap_dir, "Cargo.toml"),
          '[package]\nname = "e03wrap"\nversion = "0.1.0"\nedition = "2021"\n')
    write(os.path.join(wrap_dir, "src", "main.rs"), WRAPPER_MAIN)
    run(["cargo", "build", "--release", "-q"], wrap_dir, plain, check=True)
    wrapper = os.path.join(wrap_dir, "target", "release", "e03wrap.exe" if os.name == "nt" else "e03wrap")

    dep = os.path.join(W, "e03dep")
    write(os.path.join(dep, "Cargo.toml"), '[package]\nname = "e03dep"\nversion = "0.1.0"\nedition = "2021"\n')
    lib = os.path.join(dep, "src", "lib.rs")
    write(lib, 'pub fn value() -> &\'static str { env!("E03_VAR") }\n')
    app = os.path.join(W, "app")
    write(os.path.join(app, "Cargo.toml"),
          '[package]\nname = "app"\nversion = "0.1.0"\nedition = "2021"\n\n'
          f"[dependencies]\ne03dep = {{ path = '{dep}' }}\n")
    write(os.path.join(app, "src", "main.rs"), 'fn main() { println!("{}", e03dep::value()); }\n')

    print("E-03 with " + run(["cargo", "--version"], app, plain).stdout.strip())
    for mode in ("rustc", "native", "forward", "verbatim"):
        target = os.path.join(W, f"t-{mode}")
        env = dict(os.environ, RUSTC_WRAPPER=wrapper, E03_MODE=mode, E03_VAR="one",
                   CARGO_TARGET_DIR=target, CARGO_TERM_COLOR="never")

        def state(e):
            p = run(["cargo", "build", "-v"], app, e)
            if p.returncode != 0:
                return "error", p.stderr
            for word in ("Fresh", "Dirty", "Compiling"):
                if re.search(rf"^\s+{word} e03dep\b", p.stderr, re.M):
                    return word, p.stderr
            return "unknown", p.stderr

        past = time.time() - 3600
        os.utime(lib, (past, past))
        first = run(["cargo", "build"], app, env)
        files = re.findall(r"E03-FILE \[\w+\] replaced with:\n(.*?)E03-FILE end", first.stderr, re.S)
        unchanged, unchanged_log = state(env)
        time.sleep(1.5)
        os.utime(lib, None)  # newer than the last build, older than the next
        touched, touched_log = state(env)
        again, _ = state(env)
        env2 = dict(env, E03_VAR="two")
        changed, _ = state(env2)
        out = run([os.path.join(target, "debug", "app.exe" if os.name == "nt" else "app")], app, env2).stdout.strip()
        ok = (first.returncode == 0 and unchanged == "Fresh" and touched in ("Dirty", "Compiling")
              and again == "Fresh" and changed in ("Dirty", "Compiling") and out == "two")
        print(f"E-03 [{mode}] {'PASS' if ok else 'FAIL'}: first build exit {first.returncode}; "
              f"no change -> {unchanged}; newer source -> {touched}; then -> {again}; "
              f"E03_VAR changed -> {changed}; program prints {out!r}")
        if files:
            print(f"--- [{mode}] dep-info as written:\n{files[0].rstrip()}")
        if not ok:
            why = lambda log: sorted(set(re.findall(r"Dirty e03dep[^:]*: (.*)", log)))
            print(f"--- [{mode}] Cargo's reasons: no change {why(unchanged_log)}; newer source {why(touched_log)}")
            print(f"--- [{mode}] first build stderr (tail):\n{first.stderr[-1500:]}")
            print(f"--- [{mode}] newer-source build (tail):\n{touched_log[-1500:]}")
            if mode == "native":
                rc = 1
        if mode == "rustc":
            # debug/deps/ up to Rust 1.99, debug/build/e03dep/<hash>/out/ from 1.100 (PROP-2026-0019).
            found = [os.path.join(d, f) for d, _, fs in os.walk(os.path.join(target, "debug"))
                     for f in fs if f.startswith("e03dep") and f.endswith(".d")]
            if found:
                with open(found[0]) as f:
                    print(f"--- rustc's own dep-info ({found[0]}):\n{f.read().rstrip()}")


def e04():
    d = os.path.join(W, "e04")
    os.makedirs(d)
    f = os.path.join(d, "f")
    write(f, "x")
    names, err = 1, None
    for i in range(1, 1100):
        try:
            os.link(f, os.path.join(d, f"l{i}"))
            names += 1
        except OSError as e:
            err = e
            break
    print(f"E-04 link limit: {names} names for one file; next link: {err!r} (winerror {getattr(err, 'winerror', None)})")
    shutil.rmtree(d, ignore_errors=True)

    if os.name != "nt":
        return
    d = os.path.join(W, "e04b")
    os.makedirs(d)
    exe = os.path.join(d, "sleeper.exe")
    shutil.copy(os.path.join(os.environ.get("SystemRoot", r"C:\Windows"), "System32", "PING.EXE"), exe)
    proc = subprocess.Popen([exe, "-n", "15", "127.0.0.1"], stdout=subprocess.DEVNULL)
    time.sleep(1)
    new = os.path.join(d, "new.exe")
    write(new, "new")
    results = []
    for label, action in (
        ("rename over it", lambda: os.replace(new, exe)),
        ("remove it", lambda: os.remove(exe)),
        ("hard-link to it", lambda: os.link(exe, os.path.join(d, "link.exe"))),
        ("rename it away", lambda: os.replace(exe, os.path.join(d, "moved.exe"))),
    ):
        try:
            action()
            results.append(f"{label}: ok")
        except OSError as e:
            results.append(f"{label}: {type(e).__name__} winerror {getattr(e, 'winerror', None)}")
    proc.kill()
    print("E-04 running program's file: " + "; ".join(results))


def e06():
    if os.name == "nt":
        q = run(["fsutil", "behavior", "query", "disablelastaccess"], W)
        print(f"E-06 fsutil: {(q.stdout + q.stderr).strip()}")
    f = os.path.join(W, "e06")
    write(f, "x")
    old = 1577836800  # 2020-01-01
    os.utime(f, (old, old))
    with open(f) as h:
        h.read()
    time.sleep(1)
    atime = os.stat(f).st_atime
    print(f"E-06 probe: access time after a read {'updated' if atime > old + 86400 else 'NOT updated'} "
          f"({time.strftime('%Y-%m-%d %H:%M:%S', time.gmtime(atime))} UTC)")
    exe = os.path.join(BIN, "cargo-shared-cache" + (".exe" if os.name == "nt" else ""))
    doc = run([exe, "doctor"], W, dict(os.environ, XDG_CACHE_HOME=os.path.join(W, "cache")))
    for line in doc.stdout.splitlines():
        if re.match(r"(platform|filesystem|access times|materialization|cache directory)", line):
            print(f"E-06 doctor: {line}")


try:
    e03()
    e04()
    e06()
finally:
    shutil.rmtree(W, ignore_errors=True)
sys.exit(rc)
