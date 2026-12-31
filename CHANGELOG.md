# Changelog

All notable changes to `fleet-evidence` are documented here.

## 0.1.2 — 2026-12-30

### Fixed: float shortest-form TIE digit in the canonical tape writer

- The `Json::Float` writer used Rust std `Display`, which rounds an exact
  decimal midpoint between the two adjacent shortest round-trip forms UP:
  quilt canonical-vectors case 40 (upstream 971f9f1,
  jb0-conformance-differential.md §3.1) rendered `574536394552473.3` where
  ryū / CPython `repr` / `json.dumps` (tape.py) take the round-half-EVEN
  `574536394552473.2`. Same bug class as fleet-cell 0.2.1.
- Fix: `tape::half_even_tie_digit` — exact, bignum-free midpoint test; it
  replaces the final significant digit ONLY on a true tie. Validated
  against CPython `repr()` on 2.4M doubles, 0 mismatches.
- Published tape chains are unaffected: the fix changes bytes ONLY at tie
  digits, and re-walking the real grid PoC tape (63 recs, head
  `2246086b…ff69a`) and the fleet-state tape (36-rec prefix head
  `235c045b…0189`) with the 0.1.2 build verifies IDENTICAL heads
  (`tape OK`). New `tests/canonical_vectors.rs` pins all 43 quilt main
  vectors byte-for-byte; canonical agreement moves 29/43 → **30/43**
  (exactly the tie case). The documented exponent-form positional caveat
  (tape.rs module docs; differential §3.2 KNOWN-LIMIT) and non-ASCII
  escaping are UNCHANGED.
## 0.1.1 — 2026-12-30

### Fixed (HIGH): witness tape is now byte-compatible with the fleet Python kit

- The **0.1.0 tape format was fleet-incompatible** in both directions
  (board-lane-2026-12-30 IMPROVEMENTS #1): `verify_tape.py` rejected 0.1.0
  tapes (1-based `seq`, `"genesis"` string, non-canonical field order, and a
  newline-joined hash pre-image instead of canonical JSON), and
  `fleet-evidence verify` rejected `tape.py` tapes
  ("tape line 1: malformed JSONL"). Fixed in 0.1.1 and **verified against the
  real `verify_tape.py`** in `tests/tape_interop.rs` — both directions plus
  the live xhw/board witness fixtures.
- The tape module now adopts the `tape.py` convention exactly: 0-based
  `seq`; genesis `prev_hash` = 64 `0` chars; `sha256` over the canonical
  JSON of `{seq, ts, measurement, prev_hash}` (sorted keys, `(",", ":")`
  separators, Python `ensure_ascii` escaping); lines rendered as the same
  canonical JSON including `sha256` (field order `measurement, prev_hash,
  seq, sha256, ts`). Rationale in `docs/CLAIM-AUDIT.md` follow-up; the
  "compatible in spirit" claim of 0.1.0 is corrected here.
- **BREAKING (format only):** tapes written by 0.1.0 do not verify with
  0.1.1 and vice versa — they were never fleet-verifiable, so no cross-tool
  consumer existed; re-record any 0.1.0 decision tape with 0.1.1. API
  additions: `tape::canonical_json`, `tape::record_hash`; `Json` value tree
  stays crate-internal. Still zero dependencies.
- `schema::parse_note_from_measurement` no longer assumes `note` is the last
  field of the measurement object (canonical key order puts it second).

## 0.1.0 — 2026-12-30

First release under the fleet name. Lineage: renamed/adopted from
`SuperInstance/e-process` 0.1.3 (crates.io also carries the predecessor name
at `e-process` 0.1.3/0.1.4 — this crate supersedes it for the evidence lane,
the old name stays published and untouched; no PyPI package is related —
pypi.org/project/e-process is 404 as of this release).

### Adopted as-is (statistics engine)

- e-values (`EValue`, product/mean/guarded bet cap), betting `MeanTest`
  (aGRAPA / plug-in / fixed bets), `ConfidenceSequence`, `Monitor`
  first-crossing rule, `Error` taxonomy — all five modules and the full
  original test suite (invariants, prereg_guard, simulation, readme) pass.

### Added (fleet conventions)

- `fleet-evidence/v1` JSON schema (`schema` module): stable, hand-rolled,
  zero-dep e-value and decision reports, `weight-diff/v1` style.
- Witness hook (`tape` module): append-only hash-chained JSONL decision tape
  (`{seq, ts, measurement, prev_hash, sha256}`), unoq-witness-compatible in
  spirit (NOTE: this claim was wrong — see 0.1.1); `Tape::verify` pinpoints
  the first broken line.
- `sha256` module: incremental zero-dep SHA-256 copied from the fleet's
  `gguf-mmap` crate (MIT) with attribution.
- CLI: `fleet-evidence demo|test|monitor|verify`.
- `PROVENANCE.md`, this changelog.

### Notes

- Zero dependencies retained (`[dependencies]` empty).
