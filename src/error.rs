//! The crate's single error type.

use core::fmt;

/// Everything that can go wrong in this crate. Every variant names the
/// offending value so the caller can see what was rejected.
///
/// No library path panics on bad input; each fallible operation returns
/// `Result<_, Error>` instead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Error {
    /// An observation was outside the closed interval `[0, 1]` (this
    /// includes NaN). The betting martingales are only valid for bounded
    /// observations; rescale `[a, b]` data with `(x - a) / (b - a)` first.
    ObservationOutOfRange {
        /// The rejected observation.
        value: f64,
    },
    /// A significance level was outside the open interval `(0, 1)`.
    AlphaOutOfRange {
        /// The rejected level.
        alpha: f64,
    },
    /// A null mean was outside the open interval `(0, 1)`.
    NullMeanOutOfRange {
        /// The rejected null mean.
        value: f64,
    },
    /// The truncation fraction `c` was outside the open interval `(0, 1)`.
    MaxFractionOutOfRange {
        /// The rejected fraction.
        value: f64,
    },
    /// A fixed betting fraction was negative, infinite, or NaN.
    InvalidBet {
        /// The rejected betting fraction.
        value: f64,
    },
    /// An e-value was negative, infinite, or NaN (or its logarithm was NaN
    /// or `+inf`).
    InvalidEValue {
        /// The rejected value (an e-value or a log e-value, whichever was
        /// supplied).
        value: f64,
    },
    /// An average of zero e-values was requested.
    NoEValues,
    /// A mixture weight was negative, infinite, or NaN.
    InvalidWeight {
        /// The rejected weight.
        value: f64,
    },
    /// All mixture weights were zero, so they cannot be normalised.
    ZeroTotalWeight,
    /// A bet-cap fraction `eps` (see [`crate::EValue::guarded`]) was
    /// outside the open interval `(0, 1)`.
    GuardEpsOutOfRange {
        /// The rejected fraction.
        value: f64,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::ObservationOutOfRange { value } => {
                write!(f, "observation {value} is outside [0, 1]")
            }
            Error::AlphaOutOfRange { alpha } => {
                write!(f, "significance level {alpha} is outside (0, 1)")
            }
            Error::NullMeanOutOfRange { value } => {
                write!(f, "null mean {value} is outside (0, 1)")
            }
            Error::MaxFractionOutOfRange { value } => {
                write!(f, "truncation fraction {value} is outside (0, 1)")
            }
            Error::InvalidBet { value } => {
                write!(
                    f,
                    "betting fraction {value} is not a finite non-negative number"
                )
            }
            Error::InvalidEValue { value } => {
                write!(f, "{value} is not a valid e-value (need finite and >= 0)")
            }
            Error::NoEValues => write!(f, "cannot average an empty set of e-values"),
            Error::InvalidWeight { value } => {
                write!(
                    f,
                    "mixture weight {value} is not a finite non-negative number"
                )
            }
            Error::ZeroTotalWeight => write!(f, "mixture weights sum to zero"),
            Error::GuardEpsOutOfRange { value } => {
                write!(f, "bet-cap fraction {value} is outside (0, 1)")
            }
        }
    }
}

impl std::error::Error for Error {}

/// Check that `x` is in `[0, 1]` (NaN fails).
pub(crate) fn check_observation(x: f64) -> Result<f64, Error> {
    if (0.0..=1.0).contains(&x) {
        Ok(x)
    } else {
        Err(Error::ObservationOutOfRange { value: x })
    }
}

/// Check that `alpha` is in `(0, 1)` (NaN fails).
pub(crate) fn check_alpha(alpha: f64) -> Result<f64, Error> {
    if alpha > 0.0 && alpha < 1.0 {
        Ok(alpha)
    } else {
        Err(Error::AlphaOutOfRange { alpha })
    }
}

/// Check that a bet-cap fraction `eps` is in `(0, 1)` (NaN fails).
pub(crate) fn check_guard_eps(eps: f64) -> Result<f64, Error> {
    if eps > 0.0 && eps < 1.0 {
        Ok(eps)
    } else {
        Err(Error::GuardEpsOutOfRange { value: eps })
    }
}

/// Check that `c` is in `(0, 1)` (NaN fails).
pub(crate) fn check_max_fraction(c: f64) -> Result<f64, Error> {
    if c > 0.0 && c < 1.0 {
        Ok(c)
    } else {
        Err(Error::MaxFractionOutOfRange { value: c })
    }
}
