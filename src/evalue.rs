//! E-values in log space, Ville's threshold, and the two ways to combine
//! e-values (product and mean) together with the conditions each needs.

use crate::error::{check_alpha, check_guard_eps, Error};

/// Suggested bet-cap fraction for [`EValue::guarded`]:
/// `eps = 0.0089`, chosen so the worst single-step loss it permits is
/// `-log10(eps) ≈ 2.05` dex (see `docs/PREREG.md`). This is a
/// documented suggestion, not a default: the guard is never applied
/// unless you call [`EValue::guarded`] or [`EValue::guarded_product`],
/// and `eps` must be fixed before the stream is seen. Paper 13, whose
/// verdict rule is this crate's shipped test, pre-committed
/// `eps = 0.01` (worst single-step loss exactly 2.00 dex).
pub const DEFAULT_GUARD_EPS: f64 = 0.0089;

/// A non-negative e-value, stored as its natural logarithm.
///
/// An *e-value* for a null hypothesis `H0` is a random variable `E >= 0`
/// with `E_P[E] <= 1` for every `P` in `H0`. Large values are evidence
/// against `H0`; by Markov's inequality `P(E >= 1/alpha) <= alpha`.
///
/// Storing `ln E` instead of `E` means products are sums and long betting
/// runs never overflow: the logarithm stays finite even when `E` itself
/// would exceed `f64::MAX` (see [`EValue::value`]). The stored logarithm is
/// never NaN and never `+inf`; it is `-inf` exactly when `E = 0`.
///
/// Ordering compares the e-values themselves (larger = more evidence).
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct EValue {
    ln: f64,
}

impl EValue {
    /// The e-value 1: no evidence either way. Every e-process starts here.
    pub const ONE: EValue = EValue { ln: 0.0 };

    /// Wrap an e-value given on the natural scale.
    ///
    /// # Errors
    /// [`Error::InvalidEValue`] if `value` is negative, infinite, or NaN.
    pub fn new(value: f64) -> Result<Self, Error> {
        if value.is_finite() && value >= 0.0 {
            Ok(EValue { ln: value.ln() })
        } else {
            Err(Error::InvalidEValue { value })
        }
    }

    /// Wrap an e-value given by its natural logarithm. `-inf` (the e-value
    /// 0) is allowed; very large finite logarithms are allowed and are the
    /// reason this type exists.
    ///
    /// # Errors
    /// [`Error::InvalidEValue`] if `ln` is NaN or `+inf`.
    pub fn from_ln(ln: f64) -> Result<Self, Error> {
        if ln.is_nan() || ln == f64::INFINITY {
            Err(Error::InvalidEValue { value: ln })
        } else {
            Ok(EValue { ln })
        }
    }

    /// The natural logarithm of the e-value (exact, as stored).
    pub fn ln(self) -> f64 {
        self.ln
    }

    /// The e-value on the natural scale. Saturates to `f64::INFINITY` once
    /// `ln() > ~709.78`; use [`EValue::ln`] when the magnitude matters.
    pub fn value(self) -> f64 {
        self.ln.exp()
    }

    /// Does this e-value reject `H0` at level `alpha`, i.e. is
    /// `E >= 1/alpha`? The comparison is done in log space.
    ///
    /// # Errors
    /// [`Error::AlphaOutOfRange`] unless `0 < alpha < 1`.
    pub fn rejects(self, alpha: f64) -> Result<bool, Error> {
        Ok(self.ln >= ln_ville_threshold(alpha)?)
    }

    /// The p-value `min(1, 1/E)`. It is valid (`P(p <= a) <= a` under
    /// `H0` for every `a`) by Markov's inequality, and when computed from
    /// the running maximum of a test supermartingale it is an anytime-valid
    /// p-value by Ville's inequality.
    pub fn p_value(self) -> f64 {
        if self.ln <= 0.0 {
            1.0
        } else {
            (-self.ln).exp()
        }
    }

    /// Product of e-values, computed as a sum of logarithms.
    ///
    /// **Needs independence (or sequential validity).** The product is an
    /// e-value when the factors are independent, or more generally when
    /// each factor is an e-value *conditionally on the previous ones*
    /// (e.g. successive experiments, each designed after seeing the last).
    /// For dependent e-values the product is **not** an e-value in general:
    /// `E * E` for a single e-value `E` can have expectation far above 1.
    /// Use [`EValue::mean`] when the dependence is unknown.
    ///
    /// The empty product is [`EValue::ONE`]. A zero factor makes the
    /// product zero. Cost: O(n).
    pub fn product<I: IntoIterator<Item = EValue>>(items: I) -> EValue {
        let mut ln = 0.0_f64;
        for e in items {
            ln += e.ln;
        }
        // Finite logs are below f64::MAX each; their sum can only reach
        // +inf through absurd magnitudes, but clamp to keep the invariant.
        EValue {
            ln: ln.min(f64::MAX),
        }
    }

    /// This e-value with a **bet cap** applied: `(1 - eps) * e + eps`.
    ///
    /// For e-values that arrive from outside this crate's own betting
    /// tests — a plug-in likelihood ratio, another model's score — a
    /// single factor can be 0 (or underflow to it), and one zero factor
    /// makes [`EValue::product`] zero forever: the monitor it feeds can
    /// never alarm again. The cap mixes the factor with the no-bet
    /// factor 1, exactly the truncation [`crate::MeanTest`] already
    /// applies to its own bets. The result is at least `eps`, so one
    /// bad factor can multiply accumulated evidence by no less than
    /// `eps`: the worst single-step loss is `-log10(eps)` dex, a number
    /// stated before any data is seen.
    ///
    /// The guarded value is still an e-value: if `E[e] <= 1` then
    /// `E[(1 - eps) e + eps] = (1 - eps) E[e] + eps <= 1`. The cost is
    /// the stake tax `(1 - eps)` on every ordinary factor; `eps` must
    /// be fixed in advance, not tuned on the stream. See
    /// [`DEFAULT_GUARD_EPS`] for a suggested value. Computed in log
    /// space, so huge e-values stay finite and `e = 0` maps to exactly
    /// `eps`.
    ///
    /// # Errors
    /// [`Error::GuardEpsOutOfRange`] unless `0 < eps < 1`. Cost: O(1).
    ///
    /// ```
    /// use fleet_evidence::EValue;
    ///
    /// let zero = EValue::new(0.0)?;
    /// assert!((zero.guarded(0.01)?.value() - 0.01).abs() < 1e-15);
    /// let big = EValue::new(100.0)?;
    /// assert!((big.guarded(0.01)?.value() - 99.01).abs() < 1e-9);
    /// # Ok::<(), fleet_evidence::Error>(())
    /// ```
    pub fn guarded(self, eps: f64) -> Result<EValue, Error> {
        let eps = check_guard_eps(eps)?;
        // ln((1 - eps) * e + eps) as a two-term log-sum-exp:
        // ln(1 - eps) + ln e, and ln eps. `ln e = -inf` (e = 0) drops
        // the first term, leaving exactly ln eps.
        let ln = log_sum_exp(&[(1.0 - eps).ln() + self.ln, eps.ln()]);
        Ok(EValue { ln })
    }

    /// Product of bet-capped e-values: every factor is passed through
    /// [`EValue::guarded`] with the same `eps` before multiplying.
    ///
    /// **Same validity conditions as [`EValue::product`]** —
    /// independence, or each factor an e-value conditionally on the
    /// previous ones. The cap does not repair dependence. What it
    /// repairs is the zero: no factor can zero the product, and the
    /// worst single-step drop of the accumulated log-evidence is
    /// `-log10(eps)` dex.
    ///
    /// The plain [`EValue::product`] is unchanged and still zeroes on
    /// a zero factor; the cap is opt-in, here or per factor via
    /// [`EValue::guarded`].
    ///
    /// # Errors
    /// [`Error::GuardEpsOutOfRange`] unless `0 < eps < 1`. Cost: O(n).
    ///
    /// ```
    /// use fleet_evidence::EValue;
    ///
    /// // The hole: a zero factor through the plain product ends the
    /// // stream — the product is zero and can never recover.
    /// let naive = EValue::product([EValue::new(100.0)?, EValue::new(0.0)?]);
    /// assert_eq!(naive.value(), 0.0);
    ///
    /// // The guarded product survives the same factors.
    /// let guarded = EValue::guarded_product(
    ///     [EValue::new(100.0)?, EValue::new(0.0)?],
    ///     0.01,
    /// )?;
    /// assert!(guarded.value() > 0.0);
    /// # Ok::<(), fleet_evidence::Error>(())
    /// ```
    pub fn guarded_product<I: IntoIterator<Item = EValue>>(
        items: I,
        eps: f64,
    ) -> Result<EValue, Error> {
        let eps = check_guard_eps(eps)?;
        let mut ln = 0.0_f64;
        for e in items {
            ln += e.guarded(eps)?.ln;
        }
        Ok(EValue {
            ln: ln.min(f64::MAX),
        })
    }

    /// Arithmetic mean of e-values.
    ///
    /// **Valid under arbitrary dependence.** By linearity of expectation
    /// the mean of any e-values for the same `H0` is an e-value, however
    /// they depend on one another. Applied at every time step to
    /// e-processes for the same `H0` on a common filtration, it gives an
    /// e-process. Computed with log-sum-exp, so it does not overflow.
    ///
    /// # Errors
    /// [`Error::NoEValues`] if `items` is empty. Cost: O(n), one pass
    /// collecting the logarithms.
    pub fn mean<I: IntoIterator<Item = EValue>>(items: I) -> Result<EValue, Error> {
        let lns: Vec<f64> = items.into_iter().map(|e| e.ln).collect();
        if lns.is_empty() {
            return Err(Error::NoEValues);
        }
        let n = lns.len() as f64;
        Ok(EValue {
            ln: log_sum_exp(&lns) - n.ln(),
        })
    }

    /// Weighted mean `sum w_i E_i / sum w_i`. Valid under arbitrary
    /// dependence, like [`EValue::mean`]; weights must be fixed in advance
    /// (not chosen after looking at the e-values).
    ///
    /// # Errors
    /// [`Error::InvalidWeight`] for a negative, infinite, or NaN weight;
    /// [`Error::ZeroTotalWeight`] if the weights sum to zero (including the
    /// empty input). Cost: O(n).
    pub fn weighted_mean<I: IntoIterator<Item = (f64, EValue)>>(items: I) -> Result<EValue, Error> {
        let mut lns = Vec::new();
        let mut total = 0.0_f64;
        for (w, e) in items {
            if !(w.is_finite() && w >= 0.0) {
                return Err(Error::InvalidWeight { value: w });
            }
            total += w;
            if w > 0.0 {
                lns.push(w.ln() + e.ln);
            }
        }
        if total <= 0.0 || !total.is_finite() {
            return Err(Error::ZeroTotalWeight);
        }
        Ok(EValue {
            ln: (log_sum_exp(&lns) - total.ln()).min(f64::MAX),
        })
    }
}

impl Default for EValue {
    fn default() -> Self {
        EValue::ONE
    }
}

/// Ville's threshold `1/alpha`: a test supermartingale started at 1 ever
/// reaches it with probability at most `alpha` under the null.
///
/// # Errors
/// [`Error::AlphaOutOfRange`] unless `0 < alpha < 1`.
pub fn ville_threshold(alpha: f64) -> Result<f64, Error> {
    Ok(1.0 / check_alpha(alpha)?)
}

/// `ln(1/alpha)`, the log-space Ville threshold.
pub(crate) fn ln_ville_threshold(alpha: f64) -> Result<f64, Error> {
    Ok(-check_alpha(alpha)?.ln())
}

/// `ln(sum exp(l_i))`, stable for large and `-inf` entries. Empty input
/// gives `-inf`.
pub(crate) fn log_sum_exp(lns: &[f64]) -> f64 {
    let m = lns.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if m == f64::NEG_INFINITY {
        return f64::NEG_INFINITY;
    }
    let s: f64 = lns.iter().map(|l| (l - m).exp()).sum();
    m + s.ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn construction_rejects_bad_values() {
        assert!(EValue::new(-1e-300).is_err());
        assert!(EValue::new(f64::NAN).is_err());
        assert!(EValue::new(f64::INFINITY).is_err());
        assert!(EValue::from_ln(f64::NAN).is_err());
        assert!(EValue::from_ln(f64::INFINITY).is_err());
        assert_eq!(EValue::new(0.0).map(|e| e.ln()), Ok(f64::NEG_INFINITY));
        assert_eq!(EValue::from_ln(1e6).map(|e| e.value()), Ok(f64::INFINITY));
    }

    #[test]
    fn log_sum_exp_handles_extremes() {
        assert_eq!(log_sum_exp(&[]), f64::NEG_INFINITY);
        assert_eq!(
            log_sum_exp(&[f64::NEG_INFINITY, f64::NEG_INFINITY]),
            f64::NEG_INFINITY
        );
        let v = log_sum_exp(&[1000.0, 1000.0]);
        assert!((v - (1000.0 + 2f64.ln())).abs() < 1e-12);
        let v = log_sum_exp(&[f64::NEG_INFINITY, 3.0]);
        assert!((v - 3.0).abs() < 1e-15);
    }
}
