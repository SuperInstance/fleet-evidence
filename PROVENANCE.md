# PROVENANCE — fleet-evidence 0.1.0

## Source

- Upstream repo: `https://github.com/SuperInstance/e-process` (branch `main`)
- Upstream commit: `1bf16d02d1a81bd4719993ab5d93293f46231bc1` ("e-process 0.1.3: bet cap for outside e-values")
- Acquired: 2026-12-30 (AKST), `git clone --depth 1` on the Jetson Thor.
- Upstream license: **MIT** (`LICENSE`, Copyright (c) 2026 SuperInstance,
  Casey DiGennaro). Fleet clean-room policy check: MIT → proceed with
  attribution (AGPL would have stopped this lane).

## What was preserved unmodified

- `src/betting.rs`, `src/cs.rs`, `src/error.rs`, `src/evalue.rs`,
  `src/monitor.rs` — full e-process statistics engine, module structure
  intact. Only the crate identifier in doc tests/paths was renamed
  (`e_process::` → `fleet_evidence::`).
- `tests/invariants.rs` (18), `tests/prereg_guard.rs` (5), `tests/simulation.rs`
  (11), `tests/common/mod.rs`, `tests/readme.rs` (3; install-snippet string
  updated for the new crate name) — original tests, unmodified logic.
- `examples/` (4 files), `docs/` (`CLAIM-AUDIT.md`, `PREREG.md`), `CONTRACT.md`
  (lineage note added), `README.md` (the "textbook chapter", retargeted).

## What was added (fleet conventions)

- `src/sha256.rs` — verbatim copy of the incremental zero-dep SHA-256 from
  `~/gguf-mmap/src/sha256.rs` (MIT, same fleet), with attribution header
  (gguf-mmap upstream commit lineage: fleet `gguf-mmap` crate).
- `src/tape.rs` — append-only hash-chained JSONL decision tape
  (`{seq, ts, measurement, prev_hash, sha256}`), in the spirit of
  `~/fleet-handoff/data/unoq-witness/tape/tape.jsonl`; `Tape::verify`
  localizes tampering to the first broken line. Tests: `tests/tape.rs` (5).
- `src/schema.rs` — `fleet-evidence/v1` stable JSON schema for e-value and
  decision reports, hand-rolled like `weight-diff/v1`
  (`~/weight-diff/src/lib.rs`). Tests: `tests/schema.rs` (4).
- `src/main.rs` — CLI: `fleet-evidence demo|test|monitor|verify`. Tests:
  `tests/cli.rs` (3, run against the built binary).

## Name/registry history (from ~/fleet-handoff/NOTES.md)

- `e-process` 0.1.3 and 0.1.4 were published to crates.io under the old name
  (0.1.4 via release quest 005, 2026-12-30). `e-process` is NOT re-published
  here; `fleet-evidence` is a new crates.io name (sparse index 404 verified
  2026-12-30 before publishing).
- NOTES warning honored: the published 0.1.4 tree differed from local work
  trees. This crate is rebuilt from the **GitHub** tree at the commit above
  (0.1.3 sources), so the lineage is auditable, not from a stray local copy.
- PyPI: `e-process` returns HTTP 404 on pypi.org (checked 2026-12-30); the
  "PyPI package e-process 0.1.4" claim in the tasking is NOT confirmed.
  No PyPI relationship is implied by this crate.
- Roadmap: `~/fleet-handoff/reports/next-phase-roadmap.md` item #2
  ("Adopt nearly as-is into the evidence lane … schema + journal
  integration", size S/M).
