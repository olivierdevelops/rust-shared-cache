---
document_id: DEMO-2026-0008
title: Demo — returning to a checkout after building another (v0.5.2)
document_type: demo
status: completed
created_date: 2026-11-29
last_updated: 2026-11-29
document_revision: 1
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - cache
  - materialize
affected_versions:
  from: "0.5.1"
  to: "0.5.2"
verified_against_version: "0.5.2 (release build of the tagged source; not yet installed, because TEST-2026-0012 was still measuring with the installed v0.5.1); contrast runs use the v0.5.1 release binary (sha256 b1cb3f16…)"
verification_record: Executed 2026-11-29 10:57 +08:00, offline, ext4, rustc 1.96.0, nice 19 with 2 jobs, by docs/demos/data/demo-2026-0008/run.sh. The output below is verbatim from docs/demos/data/demo-2026-0008/output.txt, which shows the scratch directory as <tmp> and the home directory as ~.
scope: PROP-2026-0013 / INC-2026-0007. Two checkouts share one cache. They are built A, B, A, B, A, counting the units Cargo compiles, with v0.5.1 and with v0.5.2.
reason: The release rule in AGENTS.md requires a demo for each release.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-002
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 17
      roadmap_item_id: RM-001
      relationship: documents
      contribution: Shows the INC-2026-0007 fix end to end.
      local_ids: [W1]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 6
      scenario_ids: [SC-18]
      relationship: demonstrates
      local_ids: [W1]
      contribution: Returning to a checkout rebuilds only its own crate.
related_documents: [PROP-2026-0013, INC-2026-0007, REL-0.5.2, TEST-2026-0014, MAN-2026-0001]
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-29
---

# Demo — returning to a checkout after building another (v0.5.2)

## W1 — Build A, build B, then go back

Two checkouts of the same project (`app`, depending on `serde` with `derive`, `serde_json` and `libc`), one cache.

```bash
docs/demos/data/demo-2026-0008/run.sh <empty-dir> <v0.5.1 rust-cache-rustc> <v0.5.2 rust-cache-rustc>
```

```text
### v0.5.1
$ (cd checkout-a && cargo build)   # cold                 -> 13 units compiled [exit 0]
$ (cd checkout-b && cargo build)   # from the cache       -> 13 units compiled [exit 0]
$ (cd checkout-a && cargo build)   # nothing changed      -> 10 units compiled [exit 0]
       Dirty proc-macro2 v1.0.107: the dependency `proc-macro2` was rebuilt
$ (cd checkout-b && cargo build)   # nothing changed      ->  1 units compiled [exit 0]
       Dirty app v0.1.0
$ (cd checkout-a && cargo build)   # nothing changed      ->  0 units compiled [exit 0]

### v0.5.2
$ (cd checkout-a && cargo build)   # cold                 -> 13 units compiled [exit 0]
$ (cd checkout-b && cargo build)   # from the cache       -> 13 units compiled [exit 0]
$ (cd checkout-a && cargo build)   # nothing changed      ->  1 units compiled [exit 0]
       Dirty app v0.1.0
$ (cd checkout-b && cargo build)   # nothing changed      ->  0 units compiled [exit 0]
$ (cd checkout-a && cargo build)   # nothing changed      ->  0 units compiled [exit 0]
```

What to look for:
- **v0.5.1**: going back to A recompiles 10 units, dependencies included. B's restores had moved the shared
  files' times to "now". B then rebuilds its own crate once more.
- **v0.5.2**: going back to A recompiles only A's own crate (`app`). B then compiles nothing.
- "13 units compiled" in B's first build counts the units Cargo ran. Dependencies are restored from the
  cache, not compiled.

A project whose build scripts depend on crates with build scripts (bat: `cc` → `jobserver` → `libc`)
still re-runs those scripts once when you go back. See the manual, "Several checkouts and worktrees".

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-11-29 | Claude | Recorded against the v0.5.2 release build |
