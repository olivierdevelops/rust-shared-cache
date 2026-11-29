---
document_id: DEMO-2026-0009
title: Demo — going back to a checkout re-runs no build script (v0.5.3)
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
  from: "0.5.2"
  to: "0.5.3"
verified_against_version: "0.5.3 (release build of the tagged source, sha256 5441d27f…); contrast runs use the v0.5.2 release binary (sha256 47364063…)"
verification_record: Executed 2026-11-29 +08:00, offline, ext4, rustc 1.96.0, nice 19, by docs/demos/data/demo-2026-0009/run.sh. The output below is verbatim from docs/demos/data/demo-2026-0009/output.txt, which shows the scratch directory as <tmp> and the home directory as ~.
scope: PROP-2026-0014. Two checkouts whose build scripts depend on crates with build scripts (libz-sys's build script, and cc with `parallel`, which reaches libc through jobserver), built A, B, A, B, A with v0.5.2 and v0.5.3.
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
      contribution: Shows the PROP-2026-0014 fix end to end.
      local_ids: [W1]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 6
      scenario_ids: [SC-18]
      relationship: demonstrates
      local_ids: [W1]
      contribution: Going back to a checkout re-runs no build script.
related_documents: [PROP-2026-0014, REL-0.5.3, TEST-2026-0015, MAN-2026-0001]
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-29
---

# Demo — going back to a checkout re-runs no build script (v0.5.3)

## W1 — Build A, build B, then go back

Two checkouts of one project, depending on `libz-sys` (a build script that compiles or finds zlib), with
its own `build.rs` linking `cc` with the `parallel` feature, as bat's C build scripts do. One cache.

```bash
docs/demos/data/demo-2026-0009/run.sh <empty-dir> <v0.5.2 rust-cache-rustc> <v0.5.3 rust-cache-rustc>
```

```text
### v0.5.2
$ (cd checkout-a && cargo build)   # cold             ->  9 units compiled, 3 build scripts run [exit 0]
$ (cd checkout-b && cargo build)   # from the cache   ->  9 units compiled, 3 build scripts run [exit 0]
$ (cd checkout-a && cargo build)   # nothing changed  ->  2 units compiled, 2 build scripts run [exit 0]
       Dirty app v0.1.0
$ (cd checkout-b && cargo build)   # nothing changed  ->  1 units compiled, 0 build scripts run [exit 0]
       Dirty app v0.1.0
$ (cd checkout-a && cargo build)   # nothing changed  ->  0 units compiled, 0 build scripts run [exit 0]

### v0.5.3
$ (cd checkout-a && cargo build)   # cold             ->  9 units compiled, 3 build scripts run [exit 0]
$ (cd checkout-b && cargo build)   # from the cache   ->  9 units compiled, 3 build scripts run [exit 0]
$ (cd checkout-a && cargo build)   # nothing changed  ->  1 units compiled, 0 build scripts run [exit 0]
       Dirty app v0.1.0
$ (cd checkout-b && cargo build)   # nothing changed  ->  0 units compiled, 0 build scripts run [exit 0]
$ (cd checkout-a && cargo build)   # nothing changed  ->  0 units compiled, 0 build scripts run [exit 0]
```

What to look for:
- **v0.5.2**: going back to A runs 2 build scripts again (libz-sys's and the project's own), and B then
  recompiles once. B's restores had made the shared build-script inputs newer than A's last runs.
- **v0.5.3**: going back to A recompiles only A's own crate and runs no build script. B then compiles nothing.
- The first two builds are the same on both versions. Build scripts always run in a new target directory.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-11-29 | Claude | Recorded against the v0.5.3 release build |
