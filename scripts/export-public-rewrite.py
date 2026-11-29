#!/usr/bin/env python3
"""Tree rewrite for the public export (PROP-2026-0015 C-01).

Run by `export-public.sh` inside each commit's checked-out tree (`git filter-branch --tree-filter`).
It deletes every path the export does not keep, then rewrites the kept text files:

- `confidentiality: public` -> `confidentiality: public`
- `~` -> `~`
- in Markdown, a link whose target is not in the exported tree becomes its link text.

With `--check-msg` it instead filters a commit or tag message from stdin to stdout.
Deterministic: the output depends only on the tree.
"""
import os
import re
import sys

KEEP_FILES = {
    "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "README.md", "CHANGELOG.md",
    ".gitignore", "vhco-contract.json", "docs/manual.md",
}
KEEP_PREFIXES = (
    "src/", "tests/", ".github/", "scripts/", "tools/",
    "docs/manuals/", "docs/releases/", "docs/demos/",
)

LINK = re.compile(r"(!?)\[([^\]\n]*)\]\(([^)\s]+)(\s+\"[^\"\n]*\")?\)")


def kept(rel):
    return rel in KEEP_FILES or rel.startswith(KEEP_PREFIXES) or rel.startswith("LICENSE")


def rewrite_text(s):
    s = s.replace("confidentiality: public", "confidentiality: public")
    return s.replace("~", "~")


def rewrite_links(s, rel_dir, root):
    def sub(m):
        target = m.group(3)
        if "://" in target or target.startswith(("#", "mailto:")):
            return m.group(0)
        path = target.split("#", 1)[0]
        if not path:
            return m.group(0)
        resolved = os.path.normpath(os.path.join(root, rel_dir, path))
        inside = resolved == root or resolved.startswith(root + os.sep)
        if inside and os.path.exists(resolved):
            return m.group(0)
        return m.group(2)
    return LINK.sub(sub, s)


def main():
    if sys.argv[1:] == ["--check-msg"]:
        sys.stdout.write(rewrite_text(sys.stdin.read()))
        return
    root = os.path.realpath(".")
    files = []
    for d, dirs, names in os.walk(root):
        dirs[:] = [x for x in dirs if x != ".git"]
        for n in names:
            files.append(os.path.relpath(os.path.join(d, n), root).replace(os.sep, "/"))
    for rel in files:
        if not kept(rel):
            os.remove(os.path.join(root, rel))
    for d, dirs, names in os.walk(root, topdown=False):
        if d != root and not os.listdir(d):
            os.rmdir(d)
    for rel in sorted(f for f in files if kept(f)):
        p = os.path.join(root, rel)
        if os.path.islink(p):
            continue
        with open(p, "rb") as fh:
            raw = fh.read()
        if b"\0" in raw:
            continue
        try:
            s = raw.decode("utf-8")
        except UnicodeDecodeError:
            continue
        t = rewrite_text(s)
        if rel.endswith(".md"):
            t = rewrite_links(t, os.path.dirname(rel), root)
        if t != s:
            mode = os.stat(p).st_mode
            with open(p, "w", encoding="utf-8", newline="") as fh:
                fh.write(t)
            os.chmod(p, mode)


if __name__ == "__main__":
    main()
