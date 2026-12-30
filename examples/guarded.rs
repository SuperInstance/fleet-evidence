//! The bet cap, on the exact sequence that killed the naive plug-in.
//!
//! Narrated example for the fleet-evidence crate (lineage e-process 0.1.3). It replays the failure
//! recorded in paper 13: a plug-in e-process monitoring a frozen
//! decision head climbed to log10 E ≈ 113, then one confidently-wrong
//! sample — its materialised probability underflowed to exactly 0.0 in
//! float32 — crashed the accumulated evidence to exactly zero. A
//! product that hits zero stays zero: the monitor could never alarm
//! again.
//!
//! The same factors, passed through `EValue::guarded` (a bet cap:
//! `ẽ = (1 − ε)·e + ε`), survive. The numbers printed below are the
//! pre-registered verdict rule of paper 13, also shipped as
//! `tests/prereg_guard.rs`. Run with: `cargo run --example guarded`.

use fleet_evidence::{EValue, Monitor};

const LN10: f64 = std::f64::consts::LN_10;

fn log10(e: EValue) -> f64 {
    e.ln() / LN10
}

fn main() -> Result<(), fleet_evidence::Error> {
    // ---- The naive failure, reproduced in f32 ----------------------
    // 50 plug-in factors of 10^2.26 climb to log10 E ≈ 113. The bad
    // sample's factor, 10^-50 as a materialised f32 probability, is
    // exactly 0.0; its logarithm is -inf; the evidence is gone.
    let climb = 10f32.powf(2.26);
    let mut ln_sum: f32 = 0.0;
    for _ in 0..50 {
        ln_sum += climb.ln();
    }
    println!("naive climb:            log10 E = {:.1}", ln_sum as f64 / LN10);
    let bad = 1e-50f64 as f32;
    ln_sum += bad.ln();
    println!("naive after bad sample: E = {} (exactly zero, forever)", ln_sum.exp());

    // ---- The guarded version survives the same factors -------------
    // Paper 13's pre-committed eps = 0.01: worst single-step loss is
    // -log10(eps) = 2.00 dex by construction.
    let eps = 0.01;
    let mut factors: Vec<EValue> = (0..50)
        .map(|_| EValue::new(10f64.powf(2.26)).unwrap())
        .collect();
    factors.push(EValue::new(1e-50).unwrap());

    let mut min_log10 = f64::INFINITY;
    let mut prev = 0.0;
    let mut worst_drop = 0.0_f64;
    for k in 1..=factors.len() {
        let g = EValue::guarded_product(factors[..k].iter().copied(), eps)?;
        let l = log10(g);
        min_log10 = min_log10.min(l);
        worst_drop = worst_drop.max(prev - l);
        prev = l;
    }
    println!("guarded (eps = {eps}):  min log10 E = {min_log10:.3}, worst single-step drop = {worst_drop:.2} dex, final log10 E = {prev:.1}");

    // ---- What the cap costs in-distribution ------------------------
    // 200 ordinary factors of e = 1.5: compare final evidence and
    // steps to the Ville threshold log10 E >= 2, naive vs guarded.
    let stream: Vec<EValue> = (0..200).map(|_| EValue::new(1.5).unwrap()).collect();
    let naive_final = log10(EValue::product(stream.iter().copied()));
    let guarded_final = log10(EValue::guarded_product(stream.iter().copied(), eps)?);
    let cost = (naive_final - guarded_final) / naive_final;
    let steps_to = |guarded: bool| -> usize {
        let mut acc = EValue::ONE;
        for (i, &f) in stream.iter().enumerate() {
            let f = if guarded { f.guarded(eps).unwrap() } else { f };
            acc = EValue::product([acc, f]);
            if log10(acc) >= 2.0 {
                return i + 1;
            }
        }
        usize::MAX
    };
    let (n_steps, g_steps) = (steps_to(false), steps_to(true));
    println!(
        "in-distribution cost:   {:.2}% of final evidence; steps to log10 E >= 2: {n_steps} naive vs {g_steps} guarded ({:.0}% inflation)",
        cost * 100.0,
        (g_steps as f64 - n_steps as f64) / n_steps as f64 * 100.0
    );

    // ---- Feeding a Monitor -----------------------------------------
    // Guard each outside factor as it arrives; the monitor's rule is
    // unchanged, but a zero can no longer end the stream.
    let mut monitor = Monitor::new(0.05)?;
    let mut acc = EValue::ONE;
    for &f in &factors {
        acc = EValue::product([acc, f.guarded(eps)?]);
        monitor.observe(acc);
    }
    println!(
        "monitor verdict after the bad sample: {:?} (max log10 E seen = {:.1})",
        monitor.verdict(),
        log10(monitor.max_e_value())
    );
    Ok(())
}
