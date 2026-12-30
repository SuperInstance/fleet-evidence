//! Confidence sequences for a bounded mean, by inverting betting tests.

use crate::betting::{ln_factor, plug_in_lambda, Moments};
use crate::error::{check_alpha, check_max_fraction, check_observation, Error};
use crate::DEFAULT_MAX_FRACTION;

/// A closed interval `[lower, upper]` inside `[0, 1]`. It is *empty* when
/// `lower > upper`, which a running intersection can produce (an event of
/// probability at most `alpha` when the model holds; see
/// [`ConfidenceSequence::update`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interval {
    /// Lower end.
    pub lower: f64,
    /// Upper end.
    pub upper: f64,
}

impl Interval {
    /// The whole unit interval `[0, 1]`: what is known before any data.
    pub const UNIT: Interval = Interval {
        lower: 0.0,
        upper: 1.0,
    };

    /// `upper - lower`, or 0 for an empty interval.
    pub fn width(&self) -> f64 {
        (self.upper - self.lower).max(0.0)
    }

    /// Is `m` inside (ends included)?
    pub fn contains(&self, m: f64) -> bool {
        self.lower <= m && m <= self.upper
    }

    /// Is the interval empty (`lower > upper`)?
    pub fn is_empty(&self) -> bool {
        self.lower > self.upper
    }

    /// Intersection of two intervals (possibly empty).
    pub fn intersect(&self, other: &Interval) -> Interval {
        Interval {
            lower: self.lower.max(other.lower),
            upper: self.upper.min(other.upper),
        }
    }
}

/// Bisection steps per endpoint: 2^-60 is below f64 resolution on [0, 1].
const BISECTION_STEPS: u32 = 60;

/// An anytime-valid confidence sequence for the mean of `[0, 1]`-valued
/// observations with a constant conditional mean `m*`
/// (`E[X_t | X_1..X_{t-1}] = m*` for every `t`; i.i.d. data is a special
/// case).
///
/// **Guarantee.** `P(exists t >= 1: m* not in interval_t) <= alpha`. The
/// probability is over the whole infinite sequence, so the interval may be
/// inspected after every observation and the experiment stopped at any
/// data-dependent time.
///
/// **Construction.** For each candidate `m` two betting wealths are run on
/// the same data with the predictable plug-in bet `lambda_t` (which does
/// not depend on `m`):
/// `K+_t(m) = prod (1 + min(lambda_i, c/m) (x_i - m))` and
/// `K-_t(m) = prod (1 - min(lambda_i, c/(1-m)) (x_i - m))`.
/// `m` is excluded at time `t` when `K+_t(m) >= 2/alpha` or
/// `K-_t(m) >= 2/alpha`. Each wealth is a test martingale at `m = m*`, so
/// by Ville's inequality and a union bound the miscoverage is at most
/// `alpha/2 + alpha/2`. `K+` is non-increasing and `K-` non-decreasing in
/// `m`, so the excluded set is `[0, L) ∪ (U, 1]` and each end is found by
/// bisection.
///
/// **Cost.** [`ConfidenceSequence::push`] is O(1) amortised; the data are
/// stored (O(t) memory) because every candidate `m` needs its own wealth.
/// [`ConfidenceSequence::interval`] and [`ConfidenceSequence::excludes`]
/// are O(t) per evaluated `m`, so one interval costs `2 * 60` passes over
/// the data.
#[derive(Clone, Debug)]
pub struct ConfidenceSequence {
    alpha: f64,
    max_fraction: f64,
    ln_threshold: f64,
    xs: Vec<f64>,
    lambdas: Vec<f64>,
    moments: Moments,
    running: Interval,
}

impl ConfidenceSequence {
    /// A level-`(1 - alpha)` confidence sequence with truncation `c = 1/2`.
    ///
    /// # Errors
    /// [`Error::AlphaOutOfRange`] unless `0 < alpha < 1`.
    pub fn new(alpha: f64) -> Result<Self, Error> {
        Self::with_max_fraction(alpha, DEFAULT_MAX_FRACTION)
    }

    /// As [`ConfidenceSequence::new`] with an explicit truncation fraction
    /// `c` (bets on the "greater" side are capped at `c/m`, on the "less"
    /// side at `c/(1-m)`).
    ///
    /// # Errors
    /// [`Error::AlphaOutOfRange`] unless `0 < alpha < 1`;
    /// [`Error::MaxFractionOutOfRange`] unless `0 < c < 1`.
    pub fn with_max_fraction(alpha: f64, max_fraction: f64) -> Result<Self, Error> {
        let alpha = check_alpha(alpha)?;
        let max_fraction = check_max_fraction(max_fraction)?;
        Ok(ConfidenceSequence {
            alpha,
            max_fraction,
            ln_threshold: (2.0 / alpha).ln(),
            xs: Vec::new(),
            lambdas: Vec::new(),
            moments: Moments::default(),
            running: Interval::UNIT,
        })
    }

    /// The miscoverage level `alpha`.
    pub fn alpha(&self) -> f64 {
        self.alpha
    }

    /// Number of observations absorbed.
    pub fn len(&self) -> usize {
        self.xs.len()
    }

    /// Has no observation been absorbed yet?
    pub fn is_empty(&self) -> bool {
        self.xs.is_empty()
    }

    /// Absorb one observation without recomputing the interval. O(1)
    /// amortised.
    ///
    /// # Errors
    /// [`Error::ObservationOutOfRange`] unless `0 <= x <= 1`; the state is
    /// unchanged on error.
    pub fn push(&mut self, x: f64) -> Result<(), Error> {
        let x = check_observation(x)?;
        let t = self.xs.len() as u64 + 1;
        let lambda = plug_in_lambda(self.ln_threshold, self.moments.variance(), t);
        self.xs.push(x);
        self.lambdas.push(lambda);
        self.moments.push(x);
        Ok(())
    }

    /// Absorb one observation, compute the interval at the new time, and
    /// intersect it into the running interval, which is returned.
    ///
    /// The running intersection over any set of times is still a valid
    /// confidence sequence (if `m*` is in every `interval_t` it is in their
    /// intersection), and it never widens. It can come out empty; under the
    /// model this happens with probability at most `alpha`, so an empty
    /// interval is evidence that the conditional mean is not constant.
    ///
    /// Cost: O(t) for the new interval.
    ///
    /// # Errors
    /// [`Error::ObservationOutOfRange`] unless `0 <= x <= 1`.
    pub fn update(&mut self, x: f64) -> Result<Interval, Error> {
        self.push(x)?;
        let now = self.interval();
        self.running = self.running.intersect(&now);
        Ok(self.running)
    }

    /// The running intersection of every interval computed by
    /// [`ConfidenceSequence::update`] so far ([`Interval::UNIT`] if none).
    pub fn running(&self) -> Interval {
        self.running
    }

    /// `ln K+_t(m)`: the log wealth of betting that the mean exceeds `m`.
    /// Non-increasing in `m`. O(t).
    pub fn ln_wealth_greater(&self, m: f64) -> f64 {
        let cap = if m > 0.0 {
            self.max_fraction / m
        } else {
            f64::INFINITY
        };
        self.xs
            .iter()
            .zip(&self.lambdas)
            .map(|(&x, &l)| ln_factor(l.min(cap), x - m))
            .sum()
    }

    /// `ln K-_t(m)`: the log wealth of betting that the mean is below `m`.
    /// Non-decreasing in `m`. O(t).
    pub fn ln_wealth_less(&self, m: f64) -> f64 {
        let cap = if m < 1.0 {
            self.max_fraction / (1.0 - m)
        } else {
            f64::INFINITY
        };
        self.xs
            .iter()
            .zip(&self.lambdas)
            .map(|(&x, &l)| ln_factor(l.min(cap), m - x))
            .sum()
    }

    /// Is `m` excluded from the confidence set at the current time? This is
    /// the level-`alpha` sequential test of `H0: mean = m` that the
    /// sequence inverts. Values outside `[0, 1]` (and NaN) are always
    /// excluded. O(t).
    pub fn excludes(&self, m: f64) -> bool {
        if !(0.0..=1.0).contains(&m) {
            return true;
        }
        self.ln_wealth_greater(m) >= self.ln_threshold
            || self.ln_wealth_less(m) >= self.ln_threshold
    }

    /// The confidence interval at the current time (not intersected with
    /// earlier times). Ends are rounded outwards: the returned interval
    /// contains every `m` that [`ConfidenceSequence::excludes`] keeps.
    /// [`Interval::UNIT`] before any data. O(t * 120).
    pub fn interval(&self) -> Interval {
        let thr = self.ln_threshold;
        // Lower end: K+ is non-increasing in m and K+(1) <= 1 < 2/alpha.
        let lower = if self.ln_wealth_greater(0.0) < thr {
            0.0
        } else {
            // invariant: lo is excluded, hi is kept
            let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
            for _ in 0..BISECTION_STEPS {
                let mid = 0.5 * (lo + hi);
                if self.ln_wealth_greater(mid) >= thr {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            lo
        };
        // Upper end: K- is non-decreasing in m and K-(0) <= 1 < 2/alpha.
        let upper = if self.ln_wealth_less(1.0) < thr {
            1.0
        } else {
            // invariant: lo is kept, hi is excluded
            let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
            for _ in 0..BISECTION_STEPS {
                let mid = 0.5 * (lo + hi);
                if self.ln_wealth_less(mid) >= thr {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            hi
        };
        Interval { lower, upper }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_sequence_is_unit() {
        let cs = ConfidenceSequence::new(0.05).unwrap();
        assert_eq!(cs.interval(), Interval::UNIT);
        assert!(cs.is_empty());
    }

    #[test]
    fn interval_agrees_with_excludes() {
        let mut cs = ConfidenceSequence::new(0.1).unwrap();
        for i in 0..400 {
            cs.push(if i % 10 < 3 { 1.0 } else { 0.0 }).unwrap();
        }
        let iv = cs.interval();
        assert!(iv.lower > 0.0 && iv.upper < 1.0, "{iv:?}");
        for k in 0..=1000 {
            let m = k as f64 / 1000.0;
            if cs.excludes(m) {
                assert!(
                    !(iv.lower < m && m < iv.upper),
                    "m={m} excluded inside {iv:?}"
                );
            } else {
                assert!(iv.contains(m), "m={m} kept but outside {iv:?}");
            }
        }
    }
}
