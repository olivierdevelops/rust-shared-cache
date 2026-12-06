---
document_id: DEMO-2026-0011
title: Demo — v0.6.1 diagnostics (closed pipe, access times, refused venv, trim failure reasons)
document_type: demo
status: completed
created_date: 2026-12-06
last_updated: 2026-12-06
document_revision: 1
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - doctor
  - trim
affected_versions:
  from: "0.6.0"
  to: "0.6.1"
verified_against_version: "0.6.1 (release build; cargo-shared-cache sha256 35a31f5d…)"
verification_record: Executed 2026-12-06 +08:00, ext4 relatime, rustc 1.96.0, by docs/demos/data/demo-2026-0011/run.sh; output verbatim from docs/demos/data/demo-2026-0011/output.txt (scratch directory shown as <tmp>, home as ~).
scope: PROP-2026-0018 C-01 (shown on v0.6.1, which includes it), C-03, C-04, C-05.
reason: The release rule in AGENTS.md requires a demo for each release.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 19
      roadmap_item_id: RM-007
      relationship: documents
      contribution: Shows the v0.6.1 fixes.
      local_ids: [W1]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0003
      document_revision: 6
      scenario_ids: [SC-07]
      relationship: demonstrates
      local_ids: [W1]
      contribution: doctor's access-times line and the quiet pipe.
    - document_id: USECASE-2026-0004
      document_revision: 2
      scenario_ids: [SC-09]
      relationship: demonstrates
      local_ids: [W1]
      contribution: a directory that is not Cargo's is refused.
related_documents: [PROP-2026-0018, REL-0.6.1, TEST-2026-0018]
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-31
---

# Demo — v0.6.1 diagnostics

## W1

```bash
docs/demos/data/demo-2026-0011/run.sh <empty-dir> <dir with the v0.6.1 binaries>
```

```text
$ cargo shared-cache doctor | head -2
version             rust-shared-cache 0.6.1
wrapper             enabled in ~/.cargo/config.toml
[pipeline exit 141; no panic text]
$ cargo shared-cache doctor | grep "access times"
access times        updated

### a directory with only the standard CACHEDIR.TAG (as uv writes into every venv)
$ cargo shared-cache trim venv
error: venv is not a Cargo target directory and has no target/ that is
[exit 2; venv/tmp/old still there: yes]

### a trim that cannot remove a file
$ cargo shared-cache trim app
<tmp>/app/target: removed 1 superseded units, 0 incremental dirs, 0 tmp entries (28.0 KiB freed on disk)
<tmp>/app/target: failed to remove <tmp>/app/target/debug/deps/app-0de6ff922030442b.d: Permission denied (os error 13)
<tmp>/app/target: failed to remove <tmp>/app/target/debug/deps/libapp-0de6ff922030442b.rlib: Permission denied (os error 13)
<tmp>/app/target: failed to remove <tmp>/app/target/debug/deps/libapp-0de6ff922030442b.rmeta: Permission denied (os error 13)
trim: freed 28.0 KiB in 1 target dirs (0 profiles skipped; units unused for 2 days)
[exit 1]
```

What to look for:
- `doctor | head` ends with exit 141 (the pipe closed) and no panic text; v0.6.0 and earlier printed a panic.
- `access times        updated` on this ext4 `relatime` disk.
- A directory carrying only the standard `CACHEDIR.TAG` is refused with exit 2, and nothing in it is touched.
- Each file trim could not remove is named with the reason; the exit code is 1.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-12-06 | Claude | Created and executed for v0.6.1 |
