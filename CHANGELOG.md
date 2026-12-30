# Changelog

All notable changes to `fleet-evidence` are documented here.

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
  spirit; `Tape::verify` pinpoints the first broken line.
- `sha256` module: incremental zero-dep SHA-256 copied from the fleet's
  `gguf-mmap` crate (MIT) with attribution.
- CLI: `fleet-evidence demo|test|monitor|verify`.
- `PROVENANCE.md`, this changelog.

### Notes

- Zero dependencies retained (`[dependencies]` empty).
