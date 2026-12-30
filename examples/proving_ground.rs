//! Seeded proving ground. Every number printed is a deterministic function
//! of the seeds below (SplitMix64, no dependencies).
//!
//! Run: `cargo run --release --example proving_ground`

#[path = "../tests/common/mod.rs"]
mod common;

use common::{fixed_horizon_rejects, naive_peeking_rejects, SplitMix64};
use fleet_evidence::{Alternative, Bet, ConfidenceSequence, EProcess, EValue, MeanTest, Monitor};

const ALPHA: f64 = 0.05;
const Z: f64 = 1.959_964; // two-sided 5% normal quantile
const N: usize = 1000;

fn rate(hits: usize, reps: usize) -> String {
    format!("{:.4} ({hits}/{reps})", hits as f64 / reps as f64)
}

/// Run `reps` streams of length N from `draw`, peeking after every
/// observation; count streams whose e-process ever reached 1/alpha.
fn ever_rejects(
    seed: u64,
    reps: usize,
    bet: Bet,
    draw: impl Fn(&mut SplitMix64, f64) -> f64,
) -> usize {
    let mut rng = SplitMix64::new(seed);
    let mut hits = 0;
    for _ in 0..reps {
        let mut t = MeanTest::with_options(0.5, Alternative::TwoSided, bet, 0.5).expect("valid");
        let mut prev = 0.5;
        for _ in 0..N {
            let x = draw(&mut rng, prev);
            prev = x;
            t.observe(x).expect("in range");
        }
        hits += usize::from(t.has_crossed(ALPHA).expect("valid alpha"));
    }
    hits
}

fn main() {
    let reps = 10_000;
    println!("== 1. Type-I error under continuous peeking (H0: mean = 0.5 true, n = {N}, alpha = {ALPHA}, {reps} runs)");
    let bern = |r: &mut SplitMix64, _: f64| r.bernoulli(0.5);
    let unif = |r: &mut SplitMix64, _: f64| r.uniform();
    // Conditional mean 0.5 every step, spread depends on the last value.
    let mart = |r: &mut SplitMix64, prev: f64| {
        let a = if prev > 0.5 { 0.5 } else { 0.1 };
        if r.bernoulli(0.5) > 0.5 {
            0.5 + a
        } else {
            0.5 - a
        }
    };
    println!(
        "  e-process aGRAPA, Bernoulli(0.5)        : {}",
        rate(ever_rejects(101, reps, Bet::Grapa, bern), reps)
    );
    println!(
        "  e-process plug-in, Bernoulli(0.5)       : {}",
        rate(
            ever_rejects(102, reps, Bet::PlugIn { alpha: ALPHA }, bern),
            reps
        )
    );
    println!(
        "  e-process aGRAPA, Uniform(0,1)          : {}",
        rate(ever_rejects(103, reps, Bet::Grapa, unif), reps)
    );
    println!(
        "  e-process aGRAPA, non-i.i.d. martingale : {}",
        rate(ever_rejects(104, reps, Bet::Grapa, mart), reps)
    );
    let mut rng = SplitMix64::new(105);
    let (mut naive, mut fixed) = (0, 0);
    for _ in 0..reps {
        let xs: Vec<f64> = (0..N).map(|_| rng.bernoulli(0.5)).collect();
        naive += usize::from(naive_peeking_rejects(&xs, 0.5, 0.25, Z));
        fixed += usize::from(fixed_horizon_rejects(&xs, 0.5, 0.25, Z));
    }
    println!(
        "  naive z-test, peeked every step         : {}",
        rate(naive, reps)
    );
    println!(
        "  same z-test, one look at n = {N}       : {}",
        rate(fixed, reps)
    );

    let reps = 2000;
    println!("\n== 2. Power (H0: mean = 0.5 two-sided, aGRAPA, stop at first crossing, horizon {N}, {reps} runs)");
    println!(
        "  true p | e-process power | mean stop | median stop | fixed-n z-test power at n={N}"
    );
    for (k, p) in [0.55, 0.6, 0.7].into_iter().enumerate() {
        let mut rng = SplitMix64::new(200 + k as u64);
        let (mut hits, mut fixed_hits) = (0, 0);
        let mut stops = Vec::new();
        for _ in 0..reps {
            let xs: Vec<f64> = (0..N).map(|_| rng.bernoulli(p)).collect();
            fixed_hits += usize::from(fixed_horizon_rejects(&xs, 0.5, 0.25, Z));
            let mut t = MeanTest::new(0.5, Alternative::TwoSided).expect("valid");
            for (i, &x) in xs.iter().enumerate() {
                t.observe(x).expect("in range");
                if t.rejects_at(ALPHA).expect("valid alpha") {
                    hits += 1;
                    stops.push(i + 1);
                    break;
                }
            }
        }
        stops.sort_unstable();
        let mean = stops.iter().sum::<usize>() as f64 / stops.len().max(1) as f64;
        let median = stops.get(stops.len() / 2).copied().unwrap_or(0);
        println!(
            "  {p:<6} | {:<15.4} | {mean:>9.1} | {median:>11} | {:.4}",
            hits as f64 / reps as f64,
            fixed_hits as f64 / reps as f64
        );
    }

    println!("\n== 3. Confidence sequence for a Bernoulli(0.3) mean (alpha = {ALPHA}, seed 301)");
    println!("  n      | CS interval          | CS width | fixed-n Wald 95% CI width (not anytime-valid)");
    let mut rng = SplitMix64::new(301);
    let mut cs = ConfidenceSequence::new(ALPHA).expect("valid");
    let mut sum = 0.0;
    for t in 1..=10_000usize {
        let x = rng.bernoulli(0.3);
        sum += x;
        cs.push(x).expect("in range");
        if [10, 100, 1000, 10_000].contains(&t) {
            let iv = cs.interval();
            let ph = sum / t as f64;
            let wald = 2.0 * Z * (ph * (1.0 - ph) / t as f64).sqrt();
            println!(
                "  {t:<6} | [{:.4}, {:.4}]     | {:.4}   | {wald:.4}",
                iv.lower,
                iv.upper,
                iv.width()
            );
        }
    }
    let (creps, cn) = (500, 500);
    let mut rng = SplitMix64::new(302);
    let mut misses = 0;
    for _ in 0..creps {
        let mut cs = ConfidenceSequence::new(ALPHA).expect("valid");
        for _ in 0..cn {
            cs.push(rng.bernoulli(0.3)).expect("in range");
            if cs.excludes(0.3) {
                misses += 1;
                break;
            }
        }
    }
    println!(
        "  time-uniform miscoverage over t = 1..{cn}: {}",
        rate(misses, creps)
    );

    let reps = 4000;
    println!("\n== 4. Composition under the null (peeking every step, n = {N}, {reps} runs)");
    let compose = |seed: u64, mode: u8| {
        let mut rng = SplitMix64::new(seed);
        let mut hits = 0;
        for _ in 0..reps {
            let mut a = MeanTest::new(0.5, Alternative::TwoSided).expect("valid");
            let mut b = MeanTest::with_options(
                0.5,
                Alternative::TwoSided,
                Bet::PlugIn { alpha: ALPHA },
                0.5,
            )
            .expect("valid");
            let mut mon = Monitor::new(ALPHA).expect("valid");
            for _ in 0..N {
                let x = rng.bernoulli(0.5);
                a.observe(x).expect("in range");
                // mode 1: b sees an independent stream
                let y = if mode == 1 { rng.bernoulli(0.5) } else { x };
                b.observe(y).expect("in range");
                let e = match mode {
                    0 => EValue::mean([a.e_value(), b.e_value()]).expect("non-empty"),
                    1 => EValue::product([a.e_value(), b.e_value()]),
                    _ => EValue::product([a.e_value(), a.e_value()]),
                };
                mon.observe(e);
            }
            hits += usize::from(mon.rejected_at().is_some());
        }
        rate(hits, reps)
    };
    println!(
        "  mean of two tests on the same stream (valid)       : {}",
        compose(401, 0)
    );
    println!(
        "  product of tests on independent streams (valid)    : {}",
        compose(402, 1)
    );
    println!(
        "  product of a test with itself (INVALID, dependent) : {}",
        compose(403, 2)
    );
}
