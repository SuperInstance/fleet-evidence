//! Seeded Monte Carlo checks of the README's probabilistic claims:
//! type-I error control under continuous peeking, power, confidence-
//! sequence coverage, and which compositions keep validity.

mod common;

use common::{naive_peeking_rejects, slack, SplitMix64};
use fleet_evidence::{Alternative, Bet, ConfidenceSequence, EProcess, EValue, MeanTest, Monitor};

const ALPHA: f64 = 0.05;
const REPS: usize = 2000;
const N: usize = 1000;

/// Fraction of runs in which a fresh test, peeked at after every
/// observation, ever reaches 1/alpha.
fn peeking_rejection_rate<F>(seed: u64, make: impl Fn() -> MeanTest, mut draw: F) -> f64
where
    F: FnMut(&mut SplitMix64, &[f64]) -> f64,
{
    let mut rng = SplitMix64::new(seed);
    let mut rejections = 0usize;
    for _ in 0..REPS {
        let mut test = make();
        let mut mon = Monitor::new(ALPHA).unwrap();
        let mut history = Vec::with_capacity(N);
        for _ in 0..N {
            let x = draw(&mut rng, &history);
            history.push(x);
            test.observe(x).unwrap();
            mon.observe(test.e_value());
        }
        // Monitor and the test's own running max must agree.
        assert_eq!(
            mon.rejected_at().is_some(),
            test.has_crossed(ALPHA).unwrap()
        );
        if mon.rejected_at().is_some() {
            rejections += 1;
        }
    }
    rejections as f64 / REPS as f64
}

#[test]
fn type_one_error_under_peeking_bernoulli_null() {
    let rate = peeking_rejection_rate(
        1,
        || MeanTest::new(0.5, Alternative::TwoSided).unwrap(),
        |rng, _| rng.bernoulli(0.5),
    );
    assert!(rate <= ALPHA + slack(ALPHA, REPS), "rate {rate}");
}

#[test]
fn type_one_error_under_peeking_uniform_null_every_bet() {
    for (i, bet) in [Bet::Grapa, Bet::PlugIn { alpha: ALPHA }, Bet::Fixed(0.3)]
        .into_iter()
        .enumerate()
    {
        let rate = peeking_rejection_rate(
            10 + i as u64,
            || MeanTest::with_options(0.5, Alternative::TwoSided, bet, 0.5).unwrap(),
            |rng, _| rng.uniform(),
        );
        assert!(rate <= ALPHA + slack(ALPHA, REPS), "{bet:?}: rate {rate}");
    }
}

#[test]
fn type_one_error_under_peeking_non_iid_martingale_null() {
    // Conditional mean is exactly 0.3 every step, but the spread depends
    // on the past: after a high observation the next is wide, else narrow.
    let rate = peeking_rejection_rate(
        2,
        || MeanTest::new(0.3, Alternative::TwoSided).unwrap(),
        |rng, hist| {
            let wide = hist.last().is_some_and(|&x| x > 0.3);
            let a = if wide { 0.3 } else { 0.05 };
            if rng.bernoulli(0.5) > 0.5 {
                0.3 + a
            } else {
                0.3 - a
            }
        },
    );
    assert!(rate <= ALPHA + slack(ALPHA, REPS), "rate {rate}");
}

#[test]
fn one_sided_test_controls_composite_null() {
    // H0: mean <= 0.5; data have mean 0.4 (inside the composite null).
    let rate = peeking_rejection_rate(
        3,
        || MeanTest::new(0.5, Alternative::Greater).unwrap(),
        |rng, _| rng.bernoulli(0.4),
    );
    assert!(rate <= ALPHA + slack(ALPHA, REPS), "rate {rate}");
}

#[test]
fn naive_peeking_inflates_type_one_error() {
    // The problem this crate exists to solve: a 5% z-test checked after
    // every observation rejects a true null far more than 5% of the time.
    let mut rng = SplitMix64::new(4);
    let mut rejections = 0usize;
    for _ in 0..REPS {
        let xs: Vec<f64> = (0..N).map(|_| rng.bernoulli(0.5)).collect();
        if naive_peeking_rejects(&xs, 0.5, 0.25, 1.959_964) {
            rejections += 1;
        }
    }
    let rate = rejections as f64 / REPS as f64;
    assert!(rate > 4.0 * ALPHA, "naive peeking rate {rate}");
}

#[test]
fn power_under_alternative() {
    let mut rng = SplitMix64::new(5);
    let mut rejected = 0usize;
    for _ in 0..500 {
        let mut test = MeanTest::new(0.5, Alternative::TwoSided).unwrap();
        for _ in 0..N {
            test.observe(rng.bernoulli(0.6)).unwrap();
            if test.rejects_at(ALPHA).unwrap() {
                rejected += 1;
                break;
            }
        }
    }
    let power = rejected as f64 / 500.0;
    assert!(power >= 0.95, "power {power}");
}

#[test]
fn confidence_sequence_time_uniform_coverage() {
    // Miscoverage counts a run if the true mean is excluded at ANY time.
    let alpha = 0.1;
    let reps = 300;
    let n = 300;
    let mut rng = SplitMix64::new(6);
    let mut misses = 0usize;
    for _ in 0..reps {
        let mut cs = ConfidenceSequence::new(alpha).unwrap();
        let mut missed = false;
        for _ in 0..n {
            cs.push(rng.bernoulli(0.3)).unwrap();
            if cs.excludes(0.3) {
                missed = true;
                break;
            }
        }
        if missed {
            misses += 1;
        }
    }
    let rate = misses as f64 / reps as f64;
    assert!(rate <= alpha + slack(alpha, reps), "miscoverage {rate}");
}

#[test]
fn confidence_sequence_shrinks_and_running_intersection_nests() {
    let mut rng = SplitMix64::new(7);
    let mut cs = ConfidenceSequence::new(0.05).unwrap();
    let mut prev = cs.running();
    let mut width_at = Vec::new();
    for t in 1..=2000 {
        let run = cs.update(rng.bernoulli(0.7)).unwrap();
        assert!(run.lower >= prev.lower && run.upper <= prev.upper);
        prev = run;
        if t == 100 || t == 2000 {
            width_at.push(cs.interval().width());
        }
    }
    assert!(width_at[1] < width_at[0] / 2.0, "{width_at:?}");
    assert!(prev.contains(0.7));
}

#[test]
fn mean_of_dependent_fleet_evidencees_stays_valid() {
    // Two different tests on the SAME stream are strongly dependent; their
    // mean is still a test martingale on the common filtration.
    let mut rng = SplitMix64::new(8);
    let mut rejections = 0usize;
    for _ in 0..REPS {
        let mut a = MeanTest::new(0.5, Alternative::TwoSided).unwrap();
        let mut b = MeanTest::with_options(
            0.5,
            Alternative::TwoSided,
            Bet::PlugIn { alpha: ALPHA },
            0.5,
        )
        .unwrap();
        let mut mon = Monitor::new(ALPHA).unwrap();
        for _ in 0..N {
            let x = rng.bernoulli(0.5);
            a.observe(x).unwrap();
            b.observe(x).unwrap();
            mon.observe(EValue::mean([a.e_value(), b.e_value()]).unwrap());
        }
        rejections += usize::from(mon.rejected_at().is_some());
    }
    let rate = rejections as f64 / REPS as f64;
    assert!(rate <= ALPHA + slack(ALPHA, REPS), "rate {rate}");
}

#[test]
fn product_of_independent_fleet_evidencees_stays_valid() {
    let mut rng = SplitMix64::new(9);
    let mut rejections = 0usize;
    for _ in 0..REPS {
        let mut a = MeanTest::new(0.5, Alternative::TwoSided).unwrap();
        let mut b = MeanTest::new(0.2, Alternative::TwoSided).unwrap();
        let mut mon = Monitor::new(ALPHA).unwrap();
        for _ in 0..N {
            a.observe(rng.bernoulli(0.5)).unwrap();
            b.observe(rng.bernoulli(0.2)).unwrap();
            mon.observe(EValue::product([a.e_value(), b.e_value()]));
        }
        rejections += usize::from(mon.rejected_at().is_some());
    }
    let rate = rejections as f64 / REPS as f64;
    assert!(rate <= ALPHA + slack(ALPHA, REPS), "rate {rate}");
}

#[test]
fn product_of_dependent_fleet_evidencees_is_invalid() {
    // Squaring one e-process (product with itself) is NOT an e-process:
    // it crosses 1/alpha whenever K crosses 1/sqrt(alpha).
    let mut rng = SplitMix64::new(10);
    let mut rejections = 0usize;
    for _ in 0..REPS {
        let mut a = MeanTest::new(0.5, Alternative::TwoSided).unwrap();
        let mut mon = Monitor::new(ALPHA).unwrap();
        for _ in 0..N {
            a.observe(rng.bernoulli(0.5)).unwrap();
            mon.observe(EValue::product([a.e_value(), a.e_value()]));
        }
        rejections += usize::from(mon.rejected_at().is_some());
    }
    let rate = rejections as f64 / REPS as f64;
    assert!(rate > ALPHA + slack(ALPHA, REPS), "rate {rate}");
}
