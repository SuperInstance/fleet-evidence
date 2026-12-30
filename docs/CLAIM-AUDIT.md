# Claim audit — e-process 0.1.3 (2026-12-28)

Method (claim-debt rule, Duet Round 6 Q3): every capability and
number in the description, README, docs and linked paper is marked
**implemented + tested**, **implemented, untested**, or **absent**;
anything in the last two columns is debt, paid here by a test or by
narrowing the text.

## New in 0.1.3 — the bet cap

| Claim | Status |
|---|---|
| `EValue::guarded(eps)` computes `(1−ε)·e + ε`, in log space; `e = 0` maps to exactly `ε`; huge e-values stay finite | implemented + tested (`guarded_matches_the_mixture_formula_and_validates_eps`, `guarded_zero_factor_is_exactly_eps_and_product_is_unchanged`, doctests) |
| Guarded factor ≥ ε; worst single-step loss ≤ `−log10 ε` | proved (construction) + tested on the fixture (2.00 dex at ε = 0.01) |
| Guarded e-value is an e-value if the original is | proved (mixture with the constant e-value 1, README §2.2); formula grid-tested |
| Verdict rule (a)–(d) on the recorded-failure fixture | implemented + tested (`tests/prereg_guard.rs`): min log10 E = 2.256 (> −300), worst drop 2.00 dex (≤ 2.05), cost 0.82% (≤ 2%), steps 12 → 12 (≤ 25%) |
| `DEFAULT_GUARD_EPS = 0.0089` ⇒ bound ≈ 2.05 dex | tested (`suggested_default_eps_survives_the_fixture`: bound within 0.001 of 2.05; fixture worst drop ≤ 2.06) |
| Guard is opt-in, not default-on; plain `product` unchanged | tested (same test pins the plain product zeroing) |
| Paper 13's own run numbers (min 0.299, detection step 7, …) | **external measurement, attributed in README §3.3 as that experiment's numbers, not this crate's** — not re-claimed |

## Carried from 0.1.2 (re-checked, not re-measured)

| Claim | Status |
|---|---|
| Ville type-I control under peeking; naive peeking inflates (53.1% in §3.2) | theorem + simulation tests (`tests/simulation.rs`); §3.2 table is `examples/proving_ground.rs` output, labelled measured |
| Factor ≥ `1 − c`, log wealth finite, 10⁶-step run | unit/invariant tests (`tests/invariants.rs`) |
| CS monotonicity, interval/exclusion agreement, coverage | proved (README §2.5) + tested |
| Product needs independence; mean valid under any dependence | proved + exact counterexample test |
| "No dependencies", `#![forbid(unsafe_code)]`, no panics on bad input | manifest (empty `[dependencies]`), crate attribute, error-type design; all fallible ops return `Error` |

## Debt found and paid in this release

- **0.1.2's README install snippet said `e-process = "0.1.0"`** and
  the crate's own `readme_install_snippet_matches_manifest_version`
  test therefore **failed on the published 0.1.2 tarball**. Paid:
  snippet now reads `0.1.3` and the full test suite is green.
- README §5 platform line said "only been built and tested with
  rustc 1.93.1"; narrowed/updated for 0.1.3 (tested with 1.99.1).
  MSRV 1.70 remains **declared, not verified** — the README already
  says so; kept as a stated limitation, not a claim.
- `CONTRACT.md` was generated at v0.1.1 and lacked the guard;
  updated by hand for 0.1.3 (signatures + error variant added).

## Explicitly NOT claimed

- The fleet alert aggregation rule (paper 05, FAR ≈ 0.11) is **not**
  in this crate or its README: its rate is not stated against a
  declared target plus a combination method with a guarantee
  (Duet Round 6 Q2 — stays out).
- Detection *speed* of the guard against CUSUM / mixture SPRT /
  alpha-spending, and behaviour under correlated telemetry: untested
  (P5 referee), not claimed. The verdict rule tests robustness to
  one bad sample, not speed.
- The word "immunity" does not headline anything in the README or
  docs; it appears only inside the internal wording-rule statements
  (PREREG.md) that ban it.
