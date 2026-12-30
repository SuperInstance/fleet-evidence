//! An optional-stopping-safe decision rule for any stream of e-values.

use crate::error::Error;
use crate::evalue::{ln_ville_threshold, EValue};

/// What a [`Monitor`] says after each look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The e-process has not yet reached `1/alpha`; keep collecting (or
    /// stop without rejecting; that is always allowed).
    Continue,
    /// The e-process reached `1/alpha` at look number `at` (1-based).
    /// The verdict is latched: later looks keep reporting the first
    /// crossing.
    Reject {
        /// The look at which the threshold was first reached.
        at: u64,
    },
}

/// Watches an e-process look by look and rejects the first time it reaches
/// Ville's threshold `1/alpha`.
///
/// If the e-values fed in are a test supermartingale under `H0` (as every
/// [`crate::MeanTest`] is, and as means of such tests on a common
/// filtration are), then `P(Monitor ever rejects) <= alpha` under `H0`, no
/// matter how many looks are taken or when the experiment is stopped.
/// For a general e-process (bounded by a test supermartingale) the same
/// bound holds for the first-crossing rule.
///
/// The monitor stores O(1) state and each look is O(1).
///
/// ```
/// use fleet_evidence::{EValue, Monitor, Verdict};
///
/// let mut mon = Monitor::new(0.05)?;
/// assert_eq!(mon.observe(EValue::new(3.0)?), Verdict::Continue);
/// assert_eq!(mon.observe(EValue::new(25.0)?), Verdict::Reject { at: 2 });
/// assert_eq!(mon.observe(EValue::new(0.5)?), Verdict::Reject { at: 2 });
/// # Ok::<(), fleet_evidence::Error>(())
/// ```
#[derive(Clone, Debug)]
pub struct Monitor {
    alpha: f64,
    ln_threshold: f64,
    looks: u64,
    ln_max: f64,
    rejected_at: Option<u64>,
}

impl Monitor {
    /// A monitor at level `alpha`.
    ///
    /// # Errors
    /// [`Error::AlphaOutOfRange`] unless `0 < alpha < 1`.
    pub fn new(alpha: f64) -> Result<Self, Error> {
        Ok(Monitor {
            alpha,
            ln_threshold: ln_ville_threshold(alpha)?,
            looks: 0,
            ln_max: 0.0,
            rejected_at: None,
        })
    }

    /// The level `alpha`.
    pub fn alpha(&self) -> f64 {
        self.alpha
    }

    /// Record one look at the e-process and return the (latched) verdict.
    pub fn observe(&mut self, e: EValue) -> Verdict {
        self.looks += 1;
        if e.ln() > self.ln_max {
            self.ln_max = e.ln();
        }
        if self.rejected_at.is_none() && e.ln() >= self.ln_threshold {
            self.rejected_at = Some(self.looks);
        }
        self.verdict()
    }

    /// The current verdict without recording a look.
    pub fn verdict(&self) -> Verdict {
        match self.rejected_at {
            Some(at) => Verdict::Reject { at },
            None => Verdict::Continue,
        }
    }

    /// The look at which `1/alpha` was first reached, if it has been.
    pub fn rejected_at(&self) -> Option<u64> {
        self.rejected_at
    }

    /// Number of looks recorded.
    pub fn looks(&self) -> u64 {
        self.looks
    }

    /// The largest e-value seen (1 before any look, since an e-process
    /// starts at 1).
    pub fn max_e_value(&self) -> EValue {
        EValue::from_ln(self.ln_max).unwrap_or(EValue::ONE)
    }
}
