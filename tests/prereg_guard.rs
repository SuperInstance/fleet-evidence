//! Pre-registered verdict-rule tests for the 0.1.3 bet cap.
//!
//! The rule is paper 13's, written before that run and re-stated in
//! `docs/PREREG.md` before this implementation: the guarded version
//! must survive the exact sequence that killed the naive plug-in —
//! a climb to `log10 E ≈ 113`, then one confidently-wrong sample that
//! crashes the naive product to exactly 0 — with all four bounds:
//!
//! (a) guarded min log10 E > −300
//! (b) guarded worst single-step drop ≤ 2.05 dex
//! (c) in-distribution final-evidence cost ≤ 2% of naive
//! (d) steps-to-threshold (log10 E ≥ 2) inflation ≤ 25%

use fleet_evidence::{EValue, DEFAULT_GUARD_EPS};

const LN10: f64 = std::f64::consts::LN_10;

/// Paper 13's pre-committed epsilon (construction bound 2.00 dex).
const EPS_PAPER: f64 = 0.01;

fn log10(e: EValue) -> f64 {
    e.ln() / LN10
}

/// The recorded failure, reproduced: 50 plug-in factors of `10^2.26`
/// climb to `log10 E ≈ 113`; one more factor — the materialised
/// probability `10^-50` of the true label on a confidently-wrong
/// sample — underflows to exactly `0.0` in `f32` (paper 13: "the
/// materialised probability of the true label underflows to 0.0"), its
/// logarithm is `-inf`, and the naive process's evidence is exactly 0
/// from that step on, forever. Returns the final materialised e-value
/// and the pre-crash `log10 E`.
fn naive_f32_fixture() -> (f32, f64) {
    let climb = 10f32.powf(2.26);
    let mut ln_sum: f32 = 0.0;
    for _ in 0..50 {
        ln_sum += climb.ln();
    }
    let log10_before = ln_sum as f64 / std::f64::consts::LN_10;
    let bad = 1e-50f64 as f32;
    assert_eq!(bad, 0.0, "the bad factor must underflow to exactly 0 in f32");
    ln_sum += bad.ln(); // ln(0) = -inf: the evidence is gone
    (ln_sum.exp(), log10_before)
}

/// The same sequence as f64 e-values, for the guarded run.
fn fixture_factors() -> Vec<EValue> {
    let mut v: Vec<EValue> = (0..50)
        .map(|_| EValue::new(10f64.powf(2.26)).unwrap())
        .collect();
    v.push(EValue::new(1e-50).unwrap());
    v
}

fn guarded_prefix_log10s(factors: &[EValue], eps: f64) -> Vec<f64> {
    (1..=factors.len())
        .map(|k| log10(EValue::guarded_product(factors[..k].iter().copied(), eps).unwrap()))
        .collect()
}

fn worst_drop_dex(log10s: &[f64]) -> f64 {
    let mut prev = 0.0_f64; // log10 E starts at log10 1 = 0
    let mut worst = 0.0_f64;
    for &l in log10s {
        worst = worst.max(prev - l);
        prev = l;
    }
    worst
}

#[test]
fn naive_fixture_climbs_to_113_then_crashes_to_exactly_zero() {
    let (product, log10_before) = naive_f32_fixture();
    assert!(
        (log10_before - 113.0).abs() < 0.5,
        "naive climb should reach log10 E ≈ 113, got {log10_before}"
    );
    assert_eq!(product, 0.0, "naive product must crash to exactly 0");
}

#[test]
fn prereg_verdict_rule_paper13_eps() {
    let factors = fixture_factors();

    // (a) and (b) on the shifted fixture, guarded at paper 13's eps.
    let g = guarded_prefix_log10s(&factors, EPS_PAPER);
    let min_log10 = g.iter().copied().fold(f64::INFINITY, f64::min);
    let worst = worst_drop_dex(&g);
    assert!(min_log10 > -300.0, "(a) guarded min log10 E = {min_log10}");
    assert!(worst <= 2.05, "(b) guarded worst drop = {worst} dex");
    // The guarded process is not merely above the floor: it keeps
    // essentially all the evidence the naive process had built.
    let final_log10 = *g.last().unwrap();
    assert!(
        final_log10 > 100.0,
        "guarded final log10 E = {final_log10}, naive had ≈113 before the crash"
    );

    // (c) and (d) in-distribution: 200 factors of e = 1.5.
    let stream: Vec<EValue> = (0..200).map(|_| EValue::new(1.5).unwrap()).collect();
    let naive_final = log10(EValue::product(stream.iter().copied()));
    let guarded_final = log10(
        EValue::guarded_product(stream.iter().copied(), EPS_PAPER).unwrap(),
    );
    let cost = (naive_final - guarded_final) / naive_final;
    assert!(cost <= 0.02, "(c) in-distribution cost = {:.4}", cost);

    let steps_to = |guarded: bool| -> usize {
        let mut acc = EValue::ONE;
        for (i, &f) in stream.iter().enumerate() {
            let f = if guarded { f.guarded(EPS_PAPER).unwrap() } else { f };
            acc = EValue::product([acc, f]);
            if log10(acc) >= 2.0 {
                return i + 1;
            }
        }
        usize::MAX
    };
    let naive_steps = steps_to(false);
    let guarded_steps = steps_to(true);
    let inflation =
        (guarded_steps as f64 - naive_steps as f64) / naive_steps as f64;
    assert!(
        inflation <= 0.25,
        "(d) steps inflation = {inflation:.3} ({naive_steps} -> {guarded_steps})"
    );
}

#[test]
fn suggested_default_eps_survives_the_fixture() {
    assert_eq!(DEFAULT_GUARD_EPS, 0.0089);
    // The documented bound at the suggested eps: ≈ 2.05 dex.
    let bound = -DEFAULT_GUARD_EPS.log10();
    assert!((bound - 2.05).abs() < 0.001, "bound at default eps = {bound}");
    let factors = fixture_factors();
    let g = guarded_prefix_log10s(&factors, DEFAULT_GUARD_EPS);
    let min_log10 = g.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(min_log10 > -300.0, "min log10 E = {min_log10}");
    assert!(
        worst_drop_dex(&g) <= 2.06,
        "worst drop = {} dex",
        worst_drop_dex(&g)
    );
}

#[test]
fn guarded_zero_factor_is_exactly_eps_and_product_is_unchanged() {
    // The doc-test hole, as a test: a zero factor through the plain
    // product ends the stream (existing behaviour, unchanged in 0.1.3).
    let naive = EValue::product([EValue::new(100.0).unwrap(), EValue::new(0.0).unwrap()]);
    assert_eq!(naive.value(), 0.0);
    assert_eq!(naive.ln(), f64::NEG_INFINITY);

    // The guarded factor for e = 0 is exactly eps.
    let g0 = EValue::new(0.0).unwrap().guarded(EPS_PAPER).unwrap();
    assert!((g0.value() - EPS_PAPER).abs() < 1e-15);

    // The guarded product of the same factors survives.
    let g = EValue::guarded_product(
        [EValue::new(100.0).unwrap(), EValue::new(0.0).unwrap()],
        EPS_PAPER,
    )
    .unwrap();
    assert!(g.value() > 0.0 && g.ln().is_finite());
}

#[test]
fn guarded_matches_the_mixture_formula_and_validates_eps() {
    for &e in &[0.0, 0.25, 1.0, 1.5, 20.0, 1e6] {
        let g = EValue::new(e).unwrap().guarded(0.01).unwrap();
        let want = 0.99 * e + 0.01;
        assert!(
            (g.value() - want).abs() <= 1e-12 * want.max(1.0),
            "guarded({e}) = {}, want {want}",
            g.value()
        );
    }
    // A guarded e-value is an e-value whenever the original is: the
    // mixture with the constant e-value 1 cannot raise the mean.
    // (Checked on the formula grid above; the identity is
    // E[(1-eps)E + eps] = (1-eps)E[E] + eps <= 1.)
    for &bad in &[0.0, 1.0, -0.5, f64::NAN, f64::INFINITY] {
        assert!(EValue::ONE.guarded(bad).is_err(), "eps {bad} must fail");
        assert!(EValue::guarded_product([EValue::ONE], bad).is_err());
    }
    // Huge e-values stay finite in log space after guarding.
    let big = EValue::from_ln(1000.0).unwrap().guarded(0.01).unwrap();
    assert!(big.ln().is_finite() && big.ln() > 999.0);
}
