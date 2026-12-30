//! Deterministic invariant tests: one per theorem or convention stated in
//! the README, plus the error contract.

use fleet_evidence::{
    ville_threshold, Alternative, Bet, ConfidenceSequence, EProcess, EValue, Error, Interval,
    MeanTest, Monitor, Verdict,
};

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol * (1.0 + a.abs().max(b.abs()))
}

// --- Theory: the one-step martingale identity -----------------------------

/// For a {0,1} observation with P(X=1)=p, the expected wealth factor is
/// 1 + lambda (p - m): exactly 1 when p = m, at most 1 when p <= m and
/// lambda >= 0. Swept over m in {0.05..0.95} x lambda in [0, c/m] x p.
#[test]
fn expected_factor_is_one_under_null_and_at_most_one_under_composite_null() {
    let c = 0.5;
    let mut cases = 0;
    for mi in 1..20 {
        let m = mi as f64 / 20.0;
        for li in 0..=20 {
            let lambda = (c / m) * li as f64 / 20.0;
            let factor = |x: f64| 1.0 + lambda * (x - m);
            let at = |p: f64| p * factor(1.0) + (1.0 - p) * factor(0.0);
            assert!(close(at(m), 1.0, 1e-14), "m={m} lambda={lambda}");
            for pi in 0..=mi {
                let p = pi as f64 / 20.0;
                assert!(at(p) <= 1.0 + 1e-14);
            }
            assert!(factor(0.0) >= 1.0 - c - 1e-15 && factor(1.0) > 0.0);
            cases += 1;
        }
    }
    assert_eq!(cases, 19 * 21);
}

// --- Worked example checkable by hand -------------------------------------

#[test]
fn hand_checkable_fixed_bet() {
    // m = 0.5, lambda = 1 (= c/m, the cap): factors 1.5, 1.5, 0.5, 1.5.
    let mut t = MeanTest::with_options(0.5, Alternative::Greater, Bet::Fixed(1.0), 0.5).unwrap();
    let e = t.observe_all(&[1.0, 1.0, 0.0, 1.0]).unwrap();
    assert!(close(e.value(), 1.6875, 1e-15));
    assert!(close(t.max_e_value().value(), 2.25, 1e-15));
    assert!(!t.rejects_at(0.05).unwrap());
    assert!(close(t.anytime_p_value(), 1.0 / 2.25, 1e-15));
}

#[test]
fn fixed_bet_is_truncated_to_c_over_m() {
    let t = MeanTest::with_options(0.8, Alternative::TwoSided, Bet::Fixed(5.0), 0.5).unwrap();
    let (lp, lm) = t.next_bets();
    assert!(close(lp, 0.5 / 0.8, 1e-15));
    assert!(close(lm, 0.5 / 0.2, 1e-15));
}

// --- Log-space accumulation ------------------------------------------------

#[test]
fn million_step_run_stays_finite_in_log_space() {
    let mut t = MeanTest::new(0.5, Alternative::Greater).unwrap();
    for _ in 0..1_000_000 {
        t.observe(1.0).unwrap();
    }
    let e = t.e_value();
    assert!(e.ln().is_finite() && e.ln() > 1e5, "ln = {}", e.ln());
    assert_eq!(e.value(), f64::INFINITY); // natural scale saturates
    assert!(t.rejects_at(1e-300).unwrap());
    assert_eq!(t.steps(), 1_000_000);
}

#[test]
fn wealth_never_drops_more_than_one_minus_c_per_step() {
    // Adversarial: alternate extremes, then run against the bet.
    for &c in &[0.1, 0.5, 0.9] {
        for bet in [Bet::Grapa, Bet::PlugIn { alpha: 0.05 }, Bet::Fixed(100.0)] {
            for alt in [Alternative::Greater, Alternative::Less] {
                let mut t = MeanTest::with_options(0.3, alt, bet, c).unwrap();
                let mut prev = t.e_value().ln();
                for i in 0..2000 {
                    let x = if i < 1000 {
                        (i % 2) as f64
                    } else if alt == Alternative::Greater {
                        0.0
                    } else {
                        1.0
                    };
                    let now = t.observe(x).unwrap().ln();
                    assert!(now - prev >= (1.0 - c).ln() - 1e-12);
                    assert!(now.is_finite());
                    prev = now;
                }
            }
        }
    }
}

#[test]
fn two_sided_is_mean_of_one_sided_wealths() {
    let mut t = MeanTest::new(0.4, Alternative::TwoSided).unwrap();
    for i in 0..300 {
        t.observe(((i * 7) % 11) as f64 / 10.0).unwrap();
        let m = EValue::mean([t.e_value_greater(), t.e_value_less()]).unwrap();
        assert!(close(m.ln(), t.e_value().ln(), 1e-12));
    }
}

#[test]
fn anytime_p_value_is_non_increasing() {
    let mut t = MeanTest::new(0.5, Alternative::TwoSided).unwrap();
    let mut prev = 1.0;
    for i in 0..500 {
        t.observe(if i % 5 == 0 { 0.0 } else { 1.0 }).unwrap();
        let p = t.anytime_p_value();
        assert!(p <= prev && (0.0..=1.0).contains(&p));
        prev = p;
    }
}

// --- Confidence sequence ----------------------------------------------------

fn cs_with(data: impl Iterator<Item = f64>) -> ConfidenceSequence {
    let mut cs = ConfidenceSequence::new(0.05).unwrap();
    for x in data {
        cs.push(x).unwrap();
    }
    cs
}

#[test]
fn cs_wealths_are_monotone_in_m() {
    // Sweep m over 1001 grid points for three data sets.
    let sets: [Vec<f64>; 3] = [
        (0..500).map(|i| ((i * 37) % 100) as f64 / 99.0).collect(),
        (0..200)
            .map(|i| if i % 4 == 0 { 1.0 } else { 0.0 })
            .collect(),
        vec![1.0; 50],
    ];
    for data in sets {
        let cs = cs_with(data.into_iter());
        let (mut pg, mut pl) = (f64::INFINITY, f64::NEG_INFINITY);
        for k in 0..=1000 {
            let m = k as f64 / 1000.0;
            let (g, l) = (cs.ln_wealth_greater(m), cs.ln_wealth_less(m));
            assert!(g <= pg + 1e-9 && l >= pl - 1e-9, "m={m}");
            assert!(g.is_finite() && l.is_finite());
            pg = g;
            pl = l;
        }
    }
}

#[test]
fn cs_interval_is_inside_unit_and_covers_balanced_sequences() {
    // Balanced 0/1 sequences x_i = floor((i+1)p) - floor(ip): every prefix
    // has mean within 1/t of p. (Sorted data would violate the constant-
    // conditional-mean model, and the CS may then rightly exclude p.)
    for p in [0.0, 0.1, 0.5, 0.9, 1.0] {
        let data: Vec<f64> = (0..400)
            .map(|i| ((i + 1) as f64 * p).floor() - (i as f64 * p).floor())
            .collect();
        let cs = cs_with(data.into_iter());
        let iv = cs.interval();
        assert!(
            0.0 <= iv.lower && iv.lower <= iv.upper && iv.upper <= 1.0,
            "{iv:?}"
        );
        assert!(iv.contains(p), "p={p} {iv:?}");
    }
}

#[test]
fn cs_excludes_out_of_range_candidates() {
    let cs = cs_with([0.5; 10].into_iter());
    assert!(cs.excludes(-0.1) && cs.excludes(1.1) && cs.excludes(f64::NAN));
}

#[test]
fn interval_helpers() {
    let a = Interval {
        lower: 0.2,
        upper: 0.6,
    };
    let b = Interval {
        lower: 0.7,
        upper: 0.9,
    };
    assert!(a.intersect(&b).is_empty());
    assert_eq!(a.intersect(&b).width(), 0.0);
    assert!(close(a.width(), 0.4, 1e-15));
    assert_eq!(Interval::UNIT.intersect(&a), a);
}

// --- E-value algebra ----------------------------------------------------------

#[test]
fn product_and_mean_algebra() {
    let a = EValue::new(4.0).unwrap();
    let b = EValue::new(0.25).unwrap();
    let z = EValue::new(0.0).unwrap();
    assert!(close(EValue::product([a, b]).value(), 1.0, 1e-15));
    assert_eq!(EValue::product([]), EValue::ONE);
    assert_eq!(EValue::product([a, z]).value(), 0.0);
    assert!(close(EValue::mean([a, b]).unwrap().value(), 2.125, 1e-15));
    assert!(close(
        EValue::mean([z, z, a]).unwrap().value(),
        4.0 / 3.0,
        1e-15
    ));
    assert_eq!(EValue::mean(Vec::new()), Err(Error::NoEValues));
    let w = EValue::weighted_mean([(3.0, a), (1.0, b)]).unwrap();
    assert!(close(w.value(), (3.0 * 4.0 + 0.25) / 4.0, 1e-15));
    // Mean of huge log-space e-values does not overflow.
    let big = EValue::from_ln(5000.0).unwrap();
    assert!(close(EValue::mean([big, big]).unwrap().ln(), 5000.0, 1e-15));
}

#[test]
fn product_of_dependent_e_values_exact_counterexample() {
    // E = 2 with prob 1/2, else 0: E[E] = 1, but E[E * E] = 2.
    let outcomes = [EValue::new(2.0).unwrap(), EValue::new(0.0).unwrap()];
    let mean_e: f64 = outcomes.iter().map(|e| 0.5 * e.value()).sum();
    let mean_sq: f64 = outcomes
        .iter()
        .map(|&e| 0.5 * EValue::product([e, e]).value())
        .sum();
    let mean_avg: f64 = outcomes
        .iter()
        .map(|&e| 0.5 * EValue::mean([e, e]).unwrap().value())
        .sum();
    assert_eq!((mean_e, mean_sq, mean_avg), (1.0, 2.0, 1.0));
}

#[test]
fn rejection_and_p_value_conventions() {
    assert_eq!(ville_threshold(0.05), Ok(20.0));
    let e = EValue::new(20.0).unwrap();
    assert!(e.rejects(0.05).unwrap());
    assert!(!EValue::new(19.999).unwrap().rejects(0.05).unwrap());
    assert!(close(e.p_value(), 0.05, 1e-15));
    assert_eq!(EValue::new(0.3).unwrap().p_value(), 1.0);
    assert!(EValue::new(2.0).unwrap() > EValue::ONE);
}

#[test]
fn monitor_latches_first_crossing() {
    let mut m = Monitor::new(0.1).unwrap();
    for (i, v) in [1.0, 5.0, 10.0, 0.1, 50.0].into_iter().enumerate() {
        let verdict = m.observe(EValue::new(v).unwrap());
        if i < 2 {
            assert_eq!(verdict, Verdict::Continue);
        } else {
            assert_eq!(verdict, Verdict::Reject { at: 3 });
        }
    }
    assert_eq!(m.looks(), 5);
    assert!(close(m.max_e_value().value(), 50.0, 1e-14));
}

// --- Error contract -----------------------------------------------------------

#[test]
fn invalid_inputs_return_errors_not_panics() {
    for bad in [-0.1, 1.0 + 1e-12, f64::NAN, f64::INFINITY] {
        assert!(matches!(
            MeanTest::new(0.5, Alternative::Greater)
                .unwrap()
                .observe(bad),
            Err(Error::ObservationOutOfRange { .. })
        ));
        assert!(matches!(
            ConfidenceSequence::new(0.05).unwrap().push(bad),
            Err(Error::ObservationOutOfRange { .. })
        ));
    }
    for bad in [0.0, 1.0, -0.5, 2.0, f64::NAN] {
        assert!(matches!(
            ville_threshold(bad),
            Err(Error::AlphaOutOfRange { .. })
        ));
        assert!(matches!(
            Monitor::new(bad),
            Err(Error::AlphaOutOfRange { .. })
        ));
        assert!(matches!(
            ConfidenceSequence::new(bad),
            Err(Error::AlphaOutOfRange { .. })
        ));
        assert!(matches!(
            EValue::ONE.rejects(bad),
            Err(Error::AlphaOutOfRange { .. })
        ));
        assert!(matches!(
            MeanTest::new(bad, Alternative::Less),
            Err(Error::NullMeanOutOfRange { .. })
        ));
        assert!(matches!(
            MeanTest::with_options(0.5, Alternative::Less, Bet::Grapa, bad),
            Err(Error::MaxFractionOutOfRange { .. })
        ));
        assert!(matches!(
            MeanTest::with_options(0.5, Alternative::Less, Bet::PlugIn { alpha: bad }, 0.5),
            Err(Error::AlphaOutOfRange { .. })
        ));
    }
    for bad in [-1.0, f64::INFINITY, f64::NAN] {
        assert!(matches!(
            MeanTest::with_options(0.5, Alternative::Less, Bet::Fixed(bad), 0.5),
            Err(Error::InvalidBet { .. })
        ));
        assert!(matches!(
            EValue::weighted_mean([(bad, EValue::ONE)]),
            Err(Error::InvalidWeight { .. })
        ));
    }
    assert_eq!(
        EValue::weighted_mean([(0.0, EValue::ONE)]),
        Err(Error::ZeroTotalWeight)
    );
    // Every error renders a message naming the problem.
    assert!(Error::ObservationOutOfRange { value: 2.0 }
        .to_string()
        .contains('2'));
}

#[test]
fn observe_all_is_atomic_on_error() {
    let mut t = MeanTest::new(0.5, Alternative::TwoSided).unwrap();
    t.observe(1.0).unwrap();
    let before = t.e_value();
    assert!(t.observe_all(&[1.0, 1.0, 7.0]).is_err());
    assert_eq!(t.e_value(), before);
    assert_eq!(t.steps(), 1);
}

#[test]
fn sorted_data_violates_model_and_cs_excludes_overall_mean() {
    // README §5: 40 ones then 360 zeros (overall mean 0.1). The constant-
    // conditional-mean model is false, and the CS at t = 400 is about
    // [0.30, 0.39], excluding 0.1.
    let data = (0..400).map(|i| if i < 40 { 1.0 } else { 0.0 });
    let iv = cs_with(data).interval();
    assert!(!iv.contains(0.1));
    assert!(
        (iv.lower - 0.30).abs() < 0.005 && (iv.upper - 0.39).abs() < 0.005,
        "{iv:?}"
    );
}
