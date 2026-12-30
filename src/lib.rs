//! Anytime-valid inference: e-values, betting e-processes, and confidence
//! sequences for bounded means.
//!
//! A classical p-value is valid at one pre-planned sample size. Look at it
//! after every observation and stop when it dips below `alpha`, and the
//! false-positive rate climbs far above `alpha`. The objects in this crate
//! stay valid under that behaviour: by Ville's inequality a test
//! supermartingale started at 1 ever reaches `1/alpha` with probability at
//! most `alpha`, so you may peek after every observation and stop whenever
//! you like.
//!
//! * [`EValue`] — an e-value in log space, with [`EValue::product`]
//!   (needs independence) and [`EValue::mean`] (valid under any
//!   dependence). For e-values fed in from outside, [`EValue::guarded`]
//!   and [`EValue::guarded_product`] apply a bet cap so one zero factor
//!   cannot zero the accumulated evidence forever.
//! * [`MeanTest`] — a betting martingale testing the mean of
//!   `[0, 1]`-valued observations ([`Bet::Grapa`], [`Bet::PlugIn`],
//!   [`Bet::Fixed`]; one- or two-sided).
//! * [`ConfidenceSequence`] — the time-uniform confidence interval for the
//!   mean obtained by inverting those tests.
//! * [`Monitor`] — the first-crossing decision rule for any e-process.
//!
//! ```
//! use fleet_evidence::{Alternative, ConfidenceSequence, EProcess, MeanTest};
//!
//! let data = [1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0];
//! let mut test = MeanTest::new(0.5, Alternative::Greater)?;
//! let mut cs = ConfidenceSequence::new(0.05)?;
//! for &x in &data {
//!     test.observe(x)?;
//!     cs.update(x)?;
//! }
//! assert!(test.e_value().value() > 1.0);       // some evidence for > 0.5
//! assert!(cs.running().contains(0.8));         // the CS is still wide
//! # Ok::<(), fleet_evidence::Error>(())
//! ```
//!
//! The README is the textbook chapter: theory, measured numbers,
//! limitations, and references.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod betting;
mod cs;
mod error;
mod evalue;
mod monitor;
pub mod schema;
pub mod sha256;
pub mod tape;

pub use betting::{Alternative, Bet, EProcess, MeanTest, DEFAULT_MAX_FRACTION};
pub use cs::{ConfidenceSequence, Interval};
pub use error::Error;
pub use evalue::{ville_threshold, EValue, DEFAULT_GUARD_EPS};
pub use monitor::{Monitor, Verdict};
pub use schema::{DecisionReport, EvalueReport, Report, SCHEMA_TAG};
pub use tape::{Measurement, Tape, TapeEntry, TapeError, GENESIS_HASH};

/// Compiles and runs every Rust code block in README.md as a doctest.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
