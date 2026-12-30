//! The `fleet-evidence/v1` JSON schema for e-value / decision reports.
//!
//! Hand-rolled serialization in the style of `weight-diff/v1` (see the
//! `weight-diff` crate): stable field order, no dependencies, output is
//! machine-parseable JSON. Every report starts with `"schema":"fleet-evidence/v1"`.
//!
//! Two report kinds share the schema tag, discriminated by `"report"`:
//!
//! * `"evalue"` — a betting-test run: null mean, alternative, bet, steps,
//!   final e-value, anytime-valid p-value, confidence sequence, and the
//!   Ville decision at `alpha`.
//! * `"decision"` — a [`crate::Monitor`] verdict over an e-value stream,
//!   optionally with guarded (bet-capped) accumulation.
//!
//! When a report is sealed onto the witness tape (see [`crate::tape`]), the
//! `"witness"` member carries `{"seq":n,"sha256":"…"}` — the tape line that
//! commits to this report.

use crate::tape::{json_str, Measurement, Tape, TapeEntry, TapeError};
use crate::{Alternative, Bet, ConfidenceSequence, EProcess, Error, MeanTest, Monitor, Verdict};

/// The schema tag written into every report.
pub const SCHEMA_TAG: &str = "fleet-evidence/v1";

/// The bet kind, as recorded in the schema (stable strings).
pub fn bet_str(bet: Bet) -> &'static str {
    match bet {
        Bet::Grapa => "grapa",
        Bet::PlugIn { .. } => "plug_in",
        Bet::Fixed(_) => "fixed",
    }
}

/// The alternative, as recorded in the schema (stable strings).
pub fn alternative_str(a: Alternative) -> &'static str {
    match a {
        Alternative::Greater => "greater",
        Alternative::Less => "less",
        Alternative::TwoSided => "two_sided",
    }
}

/// Formats an f64 for JSON: finite values round-trip via `{:.17}` trimmed,
/// non-finite values become `null` (JSON has no NaN/inf).
pub(crate) fn jnum(v: f64) -> String {
    if !v.is_finite() {
        return "null".to_string();
    }
    let s = format!("{v:.17}");
    let t = s.trim_end_matches('0').trim_end_matches('.');
    if t.is_empty() || t == "-0" {
        "0".to_string()
    } else {
        t.to_string()
    }
}

/// A completed betting-test run, ready to serialize.
#[derive(Clone, Debug)]
pub struct EvalueReport {
    /// Subject label for this run (e.g. a fixture or experiment id).
    pub subject: String,
    /// The tested null mean.
    pub null_mean: f64,
    /// The alternative.
    pub alternative: Alternative,
    /// The betting strategy used.
    pub bet: Bet,
    /// Truncation fraction in force.
    pub max_fraction: f64,
    /// Number of observations.
    pub steps: u64,
    /// Final e-value (linear scale).
    pub e_value: f64,
    /// Final e-value, natural log scale.
    pub e_value_ln: f64,
    /// Anytime-valid p-value `min(1, 1 / max wealth)`.
    pub anytime_p_value: f64,
    /// Level the run is judged at.
    pub alpha: f64,
    /// Ville threshold `1/alpha`.
    pub threshold: f64,
    /// Whether the threshold was ever reached.
    pub rejects: bool,
    /// Lower endpoint of the final confidence sequence.
    pub cs_lower: f64,
    /// Upper endpoint of the final confidence sequence.
    pub cs_upper: f64,
    /// Confidence-sequence level.
    pub cs_alpha: f64,
}

impl EvalueReport {
    /// Snapshot a finished [`MeanTest`] plus its [`ConfidenceSequence`].
    pub fn from_run(
        subject: &str,
        test: &MeanTest,
        cs: &ConfidenceSequence,
        alpha: f64,
    ) -> Result<EvalueReport, Error> {
        Ok(EvalueReport {
            subject: subject.to_string(),
            null_mean: test.null_mean(),
            alternative: test.alternative(),
            bet: test.bet(),
            max_fraction: test.max_fraction(),
            steps: test.steps(),
            e_value: test.e_value().value(),
            e_value_ln: test.e_value().ln(),
            anytime_p_value: test.anytime_p_value(),
            alpha,
            threshold: crate::ville_threshold(alpha)?,
            rejects: test.has_crossed(alpha)?,
            cs_lower: cs.running().lower,
            cs_upper: cs.running().upper,
            cs_alpha: cs.alpha(),
        })
    }

    /// Serialize to the stable `fleet-evidence/v1` JSON (compact).
    pub fn to_json(&self) -> String {
        let mut o = String::from("{\"schema\":\"fleet-evidence/v1\",\"report\":\"evalue\"");
        o.push_str(&format!(",\"crate\":{{\"name\":\"fleet-evidence\",\"version\":{}}}", json_str(env!("CARGO_PKG_VERSION"))));
        o.push_str(&format!(",\"subject\":{}", json_str(&self.subject)));
        o.push_str(&format!(
            ",\"test\":{{\"null_mean\":{},\"alternative\":\"{}\",\"bet\":\"{}\",\"max_fraction\":{}}}",
            jnum(self.null_mean),
            alternative_str(self.alternative),
            bet_str(self.bet),
            jnum(self.max_fraction),
        ));
        o.push_str(&format!(
            ",\"steps\":{},\"e_value\":{},\"e_value_ln\":{},\"anytime_p_value\":{}",
            self.steps, jnum(self.e_value), jnum(self.e_value_ln), jnum(self.anytime_p_value),
        ));
        o.push_str(&format!(
            ",\"decision\":{{\"alpha\":{},\"threshold\":{},\"rejects\":{}}}",
            jnum(self.alpha), jnum(self.threshold), self.rejects,
        ));
        o.push_str(&format!(
            ",\"confidence_sequence\":{{\"alpha\":{},\"lower\":{},\"upper\":{}}}",
            jnum(self.cs_alpha), jnum(self.cs_lower), jnum(self.cs_upper),
        ));
        o.push('}');
        o
    }
}

/// A finished monitor run over an external e-value stream.
#[derive(Clone, Debug)]
pub struct DecisionReport {
    /// Subject label for this stream.
    pub subject: String,
    /// Level the monitor runs at.
    pub alpha: f64,
    /// Ville threshold `1/alpha`.
    pub threshold: f64,
    /// Number of looks taken.
    pub looks: u64,
    /// The latched verdict: true once `1/alpha` was reached.
    pub rejects: bool,
    /// First look (1-based) that crossed, if any.
    pub rejected_at: Option<u64>,
    /// Largest e-value seen.
    pub max_e_value: f64,
    /// Bet-cap epsilon in force (`None` if factors were used raw).
    pub guard_eps: Option<f64>,
}

impl DecisionReport {
    /// Snapshot a [`Monitor`]'s final state.
    pub fn from_monitor(subject: &str, mon: &Monitor, guard_eps: Option<f64>) -> DecisionReport {
        DecisionReport {
            subject: subject.to_string(),
            alpha: mon.alpha(),
            threshold: 1.0 / mon.alpha(),
            looks: mon.looks(),
            rejects: matches!(mon.verdict(), Verdict::Reject { .. }),
            rejected_at: mon.rejected_at(),
            max_e_value: mon.max_e_value().value(),
            guard_eps,
        }
    }

    /// Serialize to the stable `fleet-evidence/v1` JSON (compact).
    pub fn to_json(&self) -> String {
        let mut o = String::from("{\"schema\":\"fleet-evidence/v1\",\"report\":\"decision\"");
        o.push_str(&format!(",\"crate\":{{\"name\":\"fleet-evidence\",\"version\":{}}}", json_str(env!("CARGO_PKG_VERSION"))));
        o.push_str(&format!(",\"subject\":{}", json_str(&self.subject)));
        o.push_str(&format!(
            ",\"decision\":{{\"alpha\":{},\"threshold\":{},\"rejects\":{},\"rejected_at\":{}",
            jnum(self.alpha), jnum(self.threshold), self.rejects,
            match self.rejected_at { Some(n) => n.to_string(), None => "null".into() },
        ));
        o.push_str(&format!(
            ",\"guard_eps\":{}}}",
            match self.guard_eps { Some(eps) => jnum(eps), None => "null".into() },
        ));
        o.push_str(&format!(",\"looks\":{},\"max_e_value\":{}", self.looks, jnum(self.max_e_value)));
        o.push('}');
        o
    }
}

/// Any `fleet-evidence/v1` report.
#[derive(Clone, Debug)]
pub enum Report {
    /// An e-value / betting-test run.
    Evalue(EvalueReport),
    /// A monitor decision over external e-values.
    Decision(DecisionReport),
}

impl Report {
    /// Stable compact JSON.
    pub fn to_json(&self) -> String {
        match self {
            Report::Evalue(r) => r.to_json(),
            Report::Decision(r) => r.to_json(),
        }
    }

    /// The measurement this report seals onto the tape with.
    pub fn measurement(&self) -> Measurement {
        match self {
            Report::Evalue(r) => Measurement::new(
                "evalue",
                &r.subject,
                &format!("{}", jnum(r.e_value)),
            ),
            Report::Decision(r) => Measurement::new(
                "verdict",
                &r.subject,
                if r.rejects { "reject" } else { "continue" },
            ),
        }
    }

    /// Append the report to a witnessed tape and return the sealed entry.
    /// The tape line's `measurement.note` field carries the full report JSON,
    /// so the committed bytes reconstruct the report exactly.
    ///
    /// # Errors
    /// [`TapeError`] on I/O failure.
    pub fn record(&self, tape: &mut Tape) -> Result<TapeEntry, TapeError> {
        let mut m = self.measurement();
        m.note = self.to_json();
        tape.record(&m)
    }

    /// True when `line` parses as a tape line whose embedded report matches
    /// this one (chain state excluded — use [`crate::tape::Tape::verify`] for
    /// the chain).
    pub fn matches_tape_line(&self, line: &str) -> bool {
        parse_note(line).as_deref() == Some(self.to_json().as_str())
    }
}

/// Pull the report JSON out of a tape line's `measurement.note`, if present.
pub fn parse_note(line: &str) -> Option<String> {
    let mj = crate::tape::extract_object(line, "measurement")?;
    parse_note_from_measurement(&mj)
}

fn parse_note_from_measurement(mj: &str) -> Option<String> {
    let pat = "\"note\":\"";
    let start = mj.find(pat)? + pat.len();
    let rest = &mj[start..];
    // The canonical tape sorts measurement keys (kind, note, subject, value),
    // so `note` is NOT necessarily last — scan to its unescaped closing quote.
    let mut end = None;
    let mut escaped = false;
    for (i, b) in rest.bytes().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        match b {
            b'\\' => escaped = true,
            b'"' => {
                end = Some(i);
                break;
            }
            _ => {}
        }
    }
    let raw = &rest[..end?];
    // unescape
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            '/' => out.push('/'),
            other => out.push(other),
        }
    }
    Some(out)
}
