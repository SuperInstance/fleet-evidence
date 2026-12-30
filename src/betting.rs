//! Betting martingales for the mean of `[0, 1]`-valued observations.

use crate::error::{check_alpha, check_max_fraction, check_observation, Error};
use crate::evalue::{ln_ville_threshold, log_sum_exp, EValue};

/// Anything that produces a running e-value, one step at a time.
///
/// Implementors promise that, under their stated null hypothesis, the
/// sequence of [`EProcess::e_value`]s is an *e-process*: for every
/// stopping time `tau` (including ones chosen by peeking at the data),
/// `E[e_value at tau] <= 1`. The betting tests in this crate satisfy the
/// stronger property of being test supermartingales, so Ville's inequality
/// applies to their whole path.
pub trait EProcess {
    /// The current e-value (after [`EProcess::steps`] observations).
    fn e_value(&self) -> EValue;

    /// Number of observations absorbed so far.
    fn steps(&self) -> u64;

    /// Does the current e-value reach Ville's threshold `1/alpha`?
    ///
    /// Stopping the first time this is `true` and rejecting is a level-
    /// `alpha` test, however often you look.
    ///
    /// # Errors
    /// [`Error::AlphaOutOfRange`] unless `0 < alpha < 1`.
    fn rejects_at(&self, alpha: f64) -> Result<bool, Error> {
        self.e_value().rejects(alpha)
    }
}

/// Which deviation from the null mean the test bets on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alternative {
    /// `H0: E[X_t | past] <= m` for every `t`, against larger means.
    /// Only non-negative bets are placed, so the wealth is a test
    /// supermartingale under the whole composite null.
    Greater,
    /// `H0: E[X_t | past] >= m` for every `t`, against smaller means.
    Less,
    /// `H0: E[X_t | past] = m` for every `t`. The wealth is the average of
    /// the `Greater` and `Less` wealths (a "hedged" bet), which is a test
    /// martingale under `H0` because averages of martingales are
    /// martingales.
    TwoSided,
}

/// How large a bet to place before seeing each observation.
///
/// Every strategy is *predictable* (it uses only past observations) and is
/// then truncated to `[0, c/m]` on the "greater" side and `[0, c/(1-m)]`
/// on the "less" side, where `c` is the test's `max_fraction`. Truncation
/// keeps every wealth factor at least `1 - c > 0`, so the wealth can never
/// hit zero and its logarithm is always finite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bet {
    /// aGRAPA (Waudby-Smith & Ramdas 2024): bet
    /// `(mu_hat - m) / (var_hat + (mu_hat - m)^2)`, the growth-rate-optimal
    /// fraction under a second-order approximation, with predictable
    /// regularised estimates of the mean and variance. Adapts to the
    /// alternative actually present. The default.
    Grapa,
    /// Predictable plug-in (Waudby-Smith & Ramdas 2024): bet
    /// `sqrt(2 ln(2/alpha) / (var_hat * t * ln(1 + t)))` on both sides.
    /// Tuned for confidence sequences at level `alpha`; it does not look
    /// at the null mean, which is what makes the confidence sequence an
    /// interval.
    PlugIn {
        /// The level the bet size is tuned for.
        alpha: f64,
    },
    /// A constant fraction `lambda >= 0` on each side (then truncated).
    /// Useful for hand-checkable examples and for alternatives known in
    /// advance.
    Fixed(f64),
}

/// Default truncation fraction `c`; Waudby-Smith & Ramdas use 1/2 or 3/4.
pub const DEFAULT_MAX_FRACTION: f64 = 0.5;

/// Predictable, regularised running estimates of mean and variance, as in
/// Waudby-Smith & Ramdas (2024): `mu_hat_t = (1/2 + sum x) / (t + 1)`,
/// `var_hat_t = (1/4 + sum (x_i - mu_hat_i)^2) / (t + 1)`. The variance
/// estimate is always strictly positive.
#[derive(Clone, Debug, Default)]
pub(crate) struct Moments {
    t: u64,
    sum: f64,
    sq: f64,
}

impl Moments {
    pub(crate) fn mean(&self) -> f64 {
        (0.5 + self.sum) / (self.t as f64 + 1.0)
    }

    pub(crate) fn variance(&self) -> f64 {
        (0.25 + self.sq) / (self.t as f64 + 1.0)
    }

    pub(crate) fn push(&mut self, x: f64) {
        self.t += 1;
        self.sum += x;
        let mu = self.mean();
        self.sq += (x - mu) * (x - mu);
    }
}

/// The predictable plug-in bet for observation number `t` (1-based) given
/// the variance estimate from the first `t - 1` observations.
pub(crate) fn plug_in_lambda(ln_two_over_alpha: f64, variance: f64, t: u64) -> f64 {
    let t = t as f64;
    (2.0 * ln_two_over_alpha / (variance * t * t.ln_1p())).sqrt()
}

/// `ln(1 + lambda * d)` for a "greater" bet, `ln(1 - lambda * d)` for a
/// "less" bet, where `d = x - m`. Callers guarantee `lambda * |d| <= c < 1`.
#[inline]
pub(crate) fn ln_factor(lambda: f64, d: f64) -> f64 {
    (lambda * d).ln_1p()
}

/// A sequential test of the mean of `[0, 1]`-valued observations by
/// betting.
///
/// The test starts with wealth 1 and, before each observation `x_t`,
/// bets a predictable fraction `lambda_t` on `x_t - m`:
/// `K_t = K_{t-1} * (1 + lambda_t * (x_t - m))`. Under the null the wealth
/// is a nonnegative (super)martingale with `K_0 = 1`, so by Ville's
/// inequality `P(sup_t K_t >= 1/alpha) <= alpha`: you may look after every
/// observation and stop whenever you like.
///
/// Wealth is accumulated in log space with `ln_1p`, so runs of any length
/// stay finite. Each [`MeanTest::observe`] is O(1) time and the test uses
/// O(1) memory.
///
/// ```
/// use fleet_evidence::{Alternative, EProcess, MeanTest};
///
/// let mut test = MeanTest::new(0.5, Alternative::TwoSided)?;
/// for _ in 0..40 {
///     test.observe(1.0)?; // every observation above the null mean
/// }
/// assert!(test.rejects_at(0.05)?);
/// # Ok::<(), fleet_evidence::Error>(())
/// ```
#[derive(Clone, Debug)]
pub struct MeanTest {
    null_mean: f64,
    alternative: Alternative,
    bet: Bet,
    max_fraction: f64,
    ln_two_over_alpha: f64,
    moments: Moments,
    ln_plus: f64,
    ln_minus: f64,
    ln_max: f64,
    steps: u64,
}

impl MeanTest {
    /// A test of `H0` about `null_mean` with the default bet
    /// ([`Bet::Grapa`]) and truncation `c = 1/2`.
    ///
    /// # Errors
    /// [`Error::NullMeanOutOfRange`] unless `0 < null_mean < 1`. (At 0 or 1
    /// the null pins every observation to a single value and needs no
    /// test.)
    pub fn new(null_mean: f64, alternative: Alternative) -> Result<Self, Error> {
        Self::with_options(null_mean, alternative, Bet::Grapa, DEFAULT_MAX_FRACTION)
    }

    /// A test with an explicit betting strategy and truncation fraction
    /// `max_fraction = c`.
    ///
    /// # Errors
    /// [`Error::NullMeanOutOfRange`] unless `0 < null_mean < 1`;
    /// [`Error::MaxFractionOutOfRange`] unless `0 < c < 1`;
    /// [`Error::InvalidBet`] for a negative, infinite or NaN
    /// [`Bet::Fixed`]; [`Error::AlphaOutOfRange`] for a [`Bet::PlugIn`]
    /// level outside `(0, 1)`.
    pub fn with_options(
        null_mean: f64,
        alternative: Alternative,
        bet: Bet,
        max_fraction: f64,
    ) -> Result<Self, Error> {
        if !(null_mean > 0.0 && null_mean < 1.0) {
            return Err(Error::NullMeanOutOfRange { value: null_mean });
        }
        let max_fraction = check_max_fraction(max_fraction)?;
        let ln_two_over_alpha = match bet {
            Bet::Fixed(l) => {
                if !(l.is_finite() && l >= 0.0) {
                    return Err(Error::InvalidBet { value: l });
                }
                0.0
            }
            Bet::PlugIn { alpha } => (2.0 / check_alpha(alpha)?).ln(),
            Bet::Grapa => 0.0,
        };
        Ok(MeanTest {
            null_mean,
            alternative,
            bet,
            max_fraction,
            ln_two_over_alpha,
            moments: Moments::default(),
            ln_plus: 0.0,
            ln_minus: 0.0,
            ln_max: 0.0,
            steps: 0,
        })
    }

    /// The null mean `m`.
    pub fn null_mean(&self) -> f64 {
        self.null_mean
    }

    /// The alternative being bet on.
    pub fn alternative(&self) -> Alternative {
        self.alternative
    }

    /// The betting strategy.
    pub fn bet(&self) -> Bet {
        self.bet
    }

    /// The truncation fraction `c`.
    pub fn max_fraction(&self) -> f64 {
        self.max_fraction
    }

    /// The (truncated) bets `(lambda_plus, lambda_minus)` that the next
    /// observation will be multiplied against. Both are non-negative,
    /// `lambda_plus <= c/m` and `lambda_minus <= c/(1-m)`.
    pub fn next_bets(&self) -> (f64, f64) {
        let m = self.null_mean;
        let (raw_plus, raw_minus) = match self.bet {
            Bet::Grapa => {
                let d = self.moments.mean() - m;
                let g = d / (self.moments.variance() + d * d);
                (g.max(0.0), (-g).max(0.0))
            }
            Bet::PlugIn { .. } => {
                let l = plug_in_lambda(
                    self.ln_two_over_alpha,
                    self.moments.variance(),
                    self.steps + 1,
                );
                (l, l)
            }
            Bet::Fixed(l) => (l, l),
        };
        let c = self.max_fraction;
        (raw_plus.min(c / m), raw_minus.min(c / (1.0 - m)))
    }

    /// Absorb one observation and return the updated e-value.
    ///
    /// # Errors
    /// [`Error::ObservationOutOfRange`] unless `0 <= x <= 1`; the test's
    /// state is unchanged on error.
    pub fn observe(&mut self, x: f64) -> Result<EValue, Error> {
        let x = check_observation(x)?;
        let (lp, lm) = self.next_bets();
        let d = x - self.null_mean;
        self.ln_plus += ln_factor(lp, d);
        self.ln_minus += ln_factor(lm, -d);
        self.moments.push(x);
        self.steps += 1;
        let ln = self.ln_e();
        if ln > self.ln_max {
            self.ln_max = ln;
        }
        Ok(self.e_value())
    }

    /// Absorb a batch in order and return the final e-value. All values
    /// are validated first, so on error the state is unchanged.
    ///
    /// # Errors
    /// [`Error::ObservationOutOfRange`] for the first value outside
    /// `[0, 1]`.
    pub fn observe_all(&mut self, xs: &[f64]) -> Result<EValue, Error> {
        for &x in xs {
            check_observation(x)?;
        }
        for &x in xs {
            self.observe(x)?;
        }
        Ok(self.e_value())
    }

    fn ln_e(&self) -> f64 {
        match self.alternative {
            Alternative::Greater => self.ln_plus,
            Alternative::Less => self.ln_minus,
            Alternative::TwoSided => {
                log_sum_exp(&[self.ln_plus, self.ln_minus]) - core::f64::consts::LN_2
            }
        }
    }

    /// Wealth of the "greater" side alone (the e-value of
    /// [`Alternative::Greater`]), whatever the configured alternative.
    pub fn e_value_greater(&self) -> EValue {
        EValue::from_ln(self.ln_plus).unwrap_or(EValue::ONE)
    }

    /// Wealth of the "less" side alone (the e-value of
    /// [`Alternative::Less`]), whatever the configured alternative.
    pub fn e_value_less(&self) -> EValue {
        EValue::from_ln(self.ln_minus).unwrap_or(EValue::ONE)
    }

    /// The largest e-value seen so far, `max_{s <= t} K_s` (1 before any
    /// observation).
    pub fn max_e_value(&self) -> EValue {
        EValue::from_ln(self.ln_max).unwrap_or(EValue::ONE)
    }

    /// Has the wealth *ever* reached `1/alpha`? By Ville's inequality this
    /// happens with probability at most `alpha` under the null, so
    /// rejecting when it does is a valid level-`alpha` test.
    ///
    /// # Errors
    /// [`Error::AlphaOutOfRange`] unless `0 < alpha < 1`.
    pub fn has_crossed(&self, alpha: f64) -> Result<bool, Error> {
        Ok(self.ln_max >= ln_ville_threshold(alpha)?)
    }

    /// The anytime-valid p-value `min(1, 1 / max_{s <= t} K_s)`. It is
    /// non-increasing in `t` and `P(exists t: p_t <= a) <= a` under the
    /// null.
    pub fn anytime_p_value(&self) -> f64 {
        self.max_e_value().p_value()
    }
}

impl EProcess for MeanTest {
    fn e_value(&self) -> EValue {
        // ln_e is a finite sum of finite logs (factors >= 1 - c > 0).
        EValue::from_ln(self.ln_e()).unwrap_or(EValue::ONE)
    }

    fn steps(&self) -> u64 {
        self.steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moments_are_regularised_and_positive() {
        let mut m = Moments::default();
        assert_eq!(m.mean(), 0.5);
        assert_eq!(m.variance(), 0.25);
        for _ in 0..1000 {
            m.push(1.0);
        }
        assert!(m.variance() > 0.0);
        assert!(m.mean() > 0.99 && m.mean() < 1.0);
    }

    #[test]
    fn bets_respect_truncation() {
        for &m in &[0.01, 0.2, 0.5, 0.8, 0.99] {
            for bet in [Bet::Grapa, Bet::PlugIn { alpha: 0.05 }, Bet::Fixed(1e9)] {
                let mut t = MeanTest::with_options(m, Alternative::TwoSided, bet, 0.5).unwrap();
                for i in 0..50 {
                    let (lp, lm) = t.next_bets();
                    assert!(lp >= 0.0 && lp <= 0.5 / m + 1e-12);
                    assert!(lm >= 0.0 && lm <= 0.5 / (1.0 - m) + 1e-12);
                    t.observe(if i % 3 == 0 { 0.0 } else { 1.0 }).unwrap();
                }
            }
        }
    }
}
