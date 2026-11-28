---
document_id: REL-0.5.1
title: Release Notes — rust-shared-cache v0.5.1
document_type: release
status: released
created_date: 2026-11-28
last_updated: 2026-11-28
document_revision: 2
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - closure
  - cache
  - setup
affected_versions:
  from: "0.5.0"
  to: "0.5.1"
version: "0.5.1"
git_tag: v0.5.1
commit_sha: ad90110dd0bd510a5e961c0ae4b615d6c18736af
release_date: 2026-11-28
source_branch: master
previous_version: "0.5.0 (tag v0.5.0)"
applicable_environments:
  - development
audience:
  - maintainers
scope: PROP-2026-0011 / PLAN-2026-0015 — reconcile the 41 vhco sync items; CI runs the architecture gate; AGENTS.md project facts.
reason: vhco sync reported 41 old drift items, so it could not detect a new one.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-003
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 17
      roadmap_item_id: RM-009
      relationship: maintains
      contribution: The drift gate is usable and enforced in CI.
      local_ids: [U-01, U-02]
use_case_alignment:
  status: not-applicable
  reason: No user-visible change.
related_documents: [PROP-2026-0011, PLAN-2026-0015, TEST-2026-0013, REL-0.5.0]
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-28
---

# Release Notes — v0.5.1

> **Status:** Released — annotated tag `v0.5.1` on `ad90110`; not pushed, not published
> **Previous:** [REL-0.5.0](rel-0.5.0-release-notes.md) · **Plan:** PLAN-2026-0015
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.5.1 |
| Git tag | `v0.5.1` (annotated: "The design contract matches the code; CI enforces vhco validate and sync") |
| Commit | `ad90110` |
| Owner approval | PROP-2026-0011 r1 (+ C-07 per r3), ROADMAP r17 (RM-009) — 2026-11-28 |
| Key schema | 7 (unchanged) |

## Upgrade — nothing to do

No behaviour change. Keys, cache and outputs are identical to v0.5.0.

## Changed

- **U-01** `vhco sync .` reports 0 items (was 41). The changes:
  - annotation workarounds for vhco's scanner;
  - `closure/relocate.rs` split into one file per use case (the code is moved, not changed);
  - five todos moved from use cases to the adapters that implement them;
  - stale flow, infra and surface entries in the contract updated.

  See PROP-2026-0011's item table. `AGENTS.md` now lists the scanner's caveats.
- **U-02** CI runs `vhco validate` and `vhco sync`, using vhco 1.7.1 committed under `tools/` with a
  pinned SHA-256, and fails on any finding. Before, the step was skipped with a warning.
- `AGENTS.md`: the project facts describe this project; the template text that did not apply is removed.

## Fixed / Added / Removed

Nothing user-visible.

## Released Updates and Verification

U-01: TEST-2026-0013 T-01..T-06. U-02: T-08 locally; first remote CI run pending a push.

## Tests

TEST-2026-0013: 289 passed, 0 failed.

## Measured Results

NOT APPLICABLE — no runtime change.

## Incidents

None.

## Release Verification Guide and Demo

No demo: nothing user-visible changed. To check: `tools/vhco-1.7.1-linux-amd64 sync .` prints
`✓ code matches vhco-contract.json`.

## Manual / System

Unchanged.

## Source Changes

See PROP-2026-0011 F-01..F-12.

## Known Issues

- `doctor | head` prints a broken-pipe panic when the pipe closes early (pre-existing).
- vhco's scanner limitations are worked around, not fixed (AGENTS.md caveats).

## Limitations

The committed vhco binary is linux-amd64 only, which is what CI uses.

## Follow-up Work

- Adopting vhco 1.7.1's `docs check`, `assure`, `docs verify` and `docs release` (assessment given to the owner, 2026-11-28).

## Related Documents

PROP-2026-0011 ·
TEST-2026-0013

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 2 | 2026-11-28 | Oliver Luo | Released: tag `v0.5.1` on `ad90110` (owner: "approved, and yes add vhco sync to CI") |
| 1 | 2026-11-28 | Claude | Draft release note |
