# AGENTS.md — using `e-process` without a tutor

Written for an AI agent (or a human's agent) picking up this crate
cold. Everything here is backed by a doc-test or an example that
runs in CI; if this file and the code ever disagree, the code and
its tests win — file the disagreement as a documentation bug.

## What this crate is for

Use it when you need a decision rule that stays valid while you
**peek after every observation and stop whenever you like**:
testing whether the mean of a `[0, 1]`-valued stream (a pass rate, a
conversion rate, an error rate) differs from a reference value, with
a false-alarm probability bounded by `α` uniformly over time
(Ville's inequality). Also: combining e-values produced elsewhere,
with the combination rule that matches their dependence structure.

Do not use it for a single fixed-horizon test with no peeking (a
z-test is more powerful — README §1, §3.2), for unbounded or
heavy-tailed observations (rescale `[a, b]` data first, or use a
different e-process family — not provided), for drift/change-point
detection, or for many simultaneous hypotheses (use `seqe-guard`).

## Decision tree

**Which object?**

| Your problem | Type |
|---|---|
| One bounded-mean stream, peek and stop freely | `MeanTest` (aGRAPA default) + `Monitor`, or `MeanTest::has_crossed` |
| "What means are still plausible?" at every time | `ConfidenceSequence` (`.update(x)` per observation, read `.running()`) |
| E-values arrive from outside (another model, a plug-in ratio) | `EValue` values; combine per the dependence row below; cap each with `EValue::guarded` if a zero factor is possible |
| A stream of e-values, first-crossing decision only | `Monitor::new(alpha)`, `.observe(e)` per look |

**Which combination?** (README §2.2; picking wrong voids the guarantee)

| Dependence between factors | Rule |
|---|---|
| Independent, or each valid conditionally on the previous | `EValue::product` (or `guarded_product`) |
| Unknown / arbitrary dependence | `EValue::mean` / `EValue::weighted_mean` (weights fixed in advance) |
| Same stream fed twice | **Never** the product — that is the dependent counterexample in §2.2 |

**Guarded or not?**

- Factors from this crate's own `MeanTest`/`ConfidenceSequence`:
  never zero by construction (truncated at `1 − c`). No cap needed.
- Factors from outside that *can* be 0 or underflow to it: cap each
  factor with `EValue::guarded(eps)` or use
  `EValue::guarded_product(iter, eps)`. Fix `eps` before the stream;
  `DEFAULT_GUARD_EPS = 0.0089` (worst one-step loss ≈ 2.05 dex) is
  the documented suggestion, paper 13 used `0.01` (2.00 dex).
- The cap does **not** repair dependence and is **not** default-on:
  plain `product` still zeroes on a zero factor, by design.

## Failure modes and remedies

| Symptom | Cause | Remedy |
|---|---|---|
| Running product became exactly 0 and never recovers | A zero (or underflowed) outside factor went through `EValue::product` | Cap outside factors: `guarded` / `guarded_product` (README §2.2, §3.3) |
| `Error::ObservationOutOfRange` | Observation outside `[0, 1]` (incl. NaN) | Rescale `[a, b]` data with `(x − a)/(b − a)`; state is unchanged after the error |
| `Error::GuardEpsOutOfRange` | `eps ∉ (0, 1)` passed to `guarded` / `guarded_product` | Pick `eps` in `(0, 1)`, fixed in advance; see `DEFAULT_GUARD_EPS` |
| `Error::AlphaOutOfRange` / `NullMeanOutOfRange` / `MaxFractionOutOfRange` | Level, null mean or truncation outside `(0, 1)` | All three live in the open interval `(0, 1)` |
| `EValue::value()` returns `inf` | `ln E > ~709.78`; the natural scale saturates | Use `.ln()` — the log is exact and finite by design |
| Confidence sequence is much wider than a Wald interval | Expected: anytime validity costs width (1.5–2.5×, README §5) | Not a bug; use a fixed-horizon interval if you truly look once |
| Running CS interval becomes empty | The constant-conditional-mean assumption is violated by the data | Treat as evidence of drift; the CS question no longer applies (README §5) |
| Guarded stream alarms later than the naive one would | The `(1 − ε)` stake tax on ordinary factors | Bounded by the verdict rule (≤ 2% evidence cost, ≤ 25% steps on the fixture); shrink `eps` if the tax matters more than the damage bound |

## Recipes (copyable)

### 1. Peek-safe monitoring of a pass rate

See `examples/basic.rs` (runs in CI; quoted verbatim in README §3.1).

```rust
use e_process::{Alternative, EProcess, MeanTest, Monitor, Verdict};
let mut test = MeanTest::new(0.5, Alternative::Greater)?;
let mut monitor = Monitor::new(0.05)?;
for &x in &outcomes {
    test.observe(x)?;
    if let Verdict::Reject { at } = monitor.observe(test.e_value()) {
        println!("rejected after {at} looks");
        break;
    }
}
```

### 2. Outside e-values, capped, into a monitor

See `examples/guarded.rs` (runs in CI; quoted verbatim in README §3.3).

```rust
use e_process::{EValue, Monitor};
let mut monitor = Monitor::new(0.05)?;
let mut acc = EValue::ONE;
for &f in &outside_factors {
    acc = EValue::product([acc, f.guarded(0.01)?]);
    monitor.observe(acc);
}
```

### 3. Combining several tests on one stream

Advance every component one step, combine with `EValue::mean`
(any dependence) and feed one `Monitor`. Measured rejection rates
for the valid and invalid combinations are in README §3.2.

## Reading order

README §1 (why / what it is not) → §2.2 (e-values, combination, bet
cap) → §2.4–2.5 (betting, confidence sequences) → §3 (worked
examples) → `docs/PREREG.md` (the guard's verdict rule, written
before the code) → `docs/CLAIM-AUDIT.md`.
