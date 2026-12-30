# PREREG — e-process 0.1.3: the bet cap for outside e-values

Written before the implementation, 2026-12-28. Governed by the Duet
Round 6 Q2 ruling (e-guard ships inside e-process as an additive 0.1.3,
not a new crate, not 0.2.0) and by paper 13's verdict rule, which was
itself timestamped on the ProArt before the guarded run it judged.

## The hole being closed

`MeanTest` already truncates every bet so each wealth factor is at
least `1 − c`, and accumulates log wealth — the naive plug-in crash
cannot happen inside it. The open hole is e-values that arrive **from
outside**: `EValue::product` documents that "a zero factor makes the
product zero", and `Monitor` accepts any stream of e-values. One zero
(or underflowed) factor zeroes the accumulated evidence forever; the
monitor can never alarm again.

## What ships (additive only, nothing default-on)

- `EValue::guarded(eps)` — the bet cap `ẽ = (1 − ε)·e + ε`, computed in
  log space. `ẽ ≥ ε` always, so one bad factor can multiply the
  accumulated evidence by no less than `ε`.
- `EValue::guarded_product(iter, eps)` — product of guarded factors.
- `DEFAULT_GUARD_EPS = 0.0089` — a documented *suggestion*, not a
  default behaviour: `−log10(0.0089) ≈ 2.05`, so this ε caps the worst
  single-step loss at ≈ 2.05 dex. ε must be fixed before the stream is
  seen; paper 13's pre-committed value was `ε = 0.01` (bound 2.00 dex).
- Existing behaviour is unchanged: `EValue::product` still zeroes on a
  zero factor. The guard is opt-in, per factor, at the call site.

Validity: if `E[e] ≤ 1` then `E[(1−ε)e + ε] = (1−ε)E[e] + ε ≤ 1`, so a
guarded e-value is an e-value, and a guarded product of independent (or
conditionally valid) e-values is an e-value under the same conditions
as `EValue::product`. The guard does **not** fix dependence: a guarded
product of dependent e-values is still not an e-value in general.

## The pre-registered verdict rule (paper 13, §4 — the shipped test)

`tests/prereg_guard.rs` encodes the rule against a fixture that
reproduces the recorded failure: a naive plug-in product, accumulated
in `f32`, climbs to `log10 E ≈ 113` over 50 factors of `10^2.26`, then
one confidently-wrong factor (`10^-50`, which is exactly `0.0` in
`f32`) crashes the product to **exactly 0**. The guarded version must
survive that exact sequence. CURED requires **all** of:

| # | condition | bound |
|---|---|---|
| (a) | guarded min `log10 E` over the whole fixture | `> −300` |
| (b) | guarded worst single-step drop | `≤ 2.05 dex` (at paper 13's ε = 0.01 the construction bound is 2.00) |
| (c) | in-distribution final-evidence cost vs naive, same stream | `≤ 2%` |
| (d) | in-distribution steps-to-`log10 E ≥ 2` inflation vs naive | `≤ 25%` |

The in-distribution stream for (c)/(d) is 200 factors of `e = 1.5`.
A second test re-runs the fixture at the suggested `ε = 0.0089` and
requires survival with worst single-step drop `≤ 2.06 dex` (the
`≈ 2.05` bound at that ε, float tolerance included).

## Wording rule (binding, Duet §8 A2)

The README leads with the failure — "one bad sample blinds the naive
monitor" — and its cost. The guard is called a **bet cap**. The word
"immunity" does not headline anything. The fleet alert aggregation
rule from paper 05 stays out: its 0.11 false-alarm rate is not stated
against a declared target plus a combination method with a guarantee.

## Claim audit rule

Every claim in the README is implemented and tested, or narrowed.
`docs/CLAIM-AUDIT.md` records the audit for 0.1.3.
