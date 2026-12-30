//! Tiny deterministic PRNG and simulation helpers shared by the tests and
//! the proving-ground example (no dependencies).
#![allow(dead_code)]

/// SplitMix64 (Steele, Lea & Flood 2014): 64-bit state, integer-only and
/// therefore bit-identical across platforms.
#[derive(Clone, Debug)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        SplitMix64 { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform on [0, 1) with 53 random bits.
    pub fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// 1.0 with probability p, else 0.0.
    pub fn bernoulli(&mut self, p: f64) -> f64 {
        if self.uniform() < p {
            1.0
        } else {
            0.0
        }
    }
}

/// The naive "peeking" z-test: after every observation compute
/// z = (mean - m) / sqrt(var0 / t) with the *null* variance `var0` and
/// reject the first time |z| >= z_crit. Returns true if it ever rejects
/// within the sample.
pub fn naive_peeking_rejects(xs: &[f64], m: f64, var0: f64, z_crit: f64) -> bool {
    let mut sum = 0.0;
    for (i, &x) in xs.iter().enumerate() {
        sum += x;
        let t = (i + 1) as f64;
        let z = (sum / t - m) / (var0 / t).sqrt();
        if z.abs() >= z_crit {
            return true;
        }
    }
    false
}

/// The same z-test, looked at once, at the end (the valid fixed-horizon
/// use).
pub fn fixed_horizon_rejects(xs: &[f64], m: f64, var0: f64, z_crit: f64) -> bool {
    let t = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / t;
    ((mean - m) / (var0 / t).sqrt()).abs() >= z_crit
}

/// Three-sigma Monte Carlo slack for a rate near `p` from `reps` runs.
pub fn slack(p: f64, reps: usize) -> f64 {
    3.0 * (p * (1.0 - p) / reps as f64).sqrt()
}
