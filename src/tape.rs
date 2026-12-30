//! Append-only, hash-chained decision tape (JSONL).
//!
//! One line per decision record, every line chained to the last by SHA-256,
//! in the spirit of the fleet witness tapes
//! (`~/fleet-handoff/data/unoq-witness/tape/tape.jsonl`): tampering with or
//! dropping any earlier line breaks every later `prev_hash`.
//!
//! Line shape (field order is fixed — the digest is computed over the
//! canonical chain input, not the rendered text):
//!
//! ```json
//! {"seq":1,"ts":1798400000,"measurement":{"kind":"evalue","e_value":25.0},"prev_hash":"genesis","sha256":"…"}
//! ```
//!
//! `sha256` is `sha256_hex("{seq}\n{ts}\n{measurement}\n{prev_hash}")` where
//! `measurement` is the compact JSON payload string; the next line's
//! `prev_hash` is that digest. Zero dependencies (see [`crate::sha256`]).

use crate::sha256::sha256_hex;
use std::fmt;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The `prev_hash` value used by the first entry of a tape.
pub const GENESIS_HASH: &str = "genesis";

/// One tape record before it is chained.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Measurement {
    /// Short discriminator, e.g. `"evalue"`, `"verdict"`, `"cs"`.
    pub kind: String,
    /// Free-form subject label (test id, monitor id, …). May be empty.
    pub subject: String,
    /// The measured quantity rendered as a finite decimal. Empty if none.
    pub value: String,
    /// Optional human/JSON note. May be empty.
    pub note: String,
}

impl Measurement {
    /// A measurement with kind + subject + finite value.
    pub fn new(kind: &str, subject: &str, value: &str) -> Measurement {
        Measurement {
            kind: kind.to_string(),
            subject: subject.to_string(),
            value: value.to_string(),
            note: String::new(),
        }
    }

    /// Compact canonical JSON for this measurement (escaping control
    /// characters and `"`/`\` the same way JSON requires).
    pub fn to_json(&self) -> String {
        let mut o = String::from("{\"kind\":");
        o.push_str(&json_str(&self.kind));
        o.push_str(",\"subject\":");
        o.push_str(&json_str(&self.subject));
        o.push_str(",\"value\":");
        o.push_str(&json_str(&self.value));
        o.push_str(",\"note\":");
        o.push_str(&json_str(&self.note));
        o.push('}');
        o
    }

    /// The pre-image that `sha256` digests: `"{seq}\n{ts}\n{json}\n{prev}"`.
    pub fn chain_input(seq: u64, ts: i64, measurement_json: &str, prev_hash: &str) -> String {
        format!("{seq}\n{ts}\n{measurement_json}\n{prev_hash}")
    }
}

/// Errors from writing or verifying a tape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TapeError {
    /// The tape path could not be read or written (OS error text included).
    Io(String),
    /// A line was not valid tape JSONL with the expected fields.
    MalformedLine { /// 1-based line number.
        line: u64, },
    /// The sequence counter skipped or repeated.
    BadSeq { /// 1-based line number.
        line: u64, /// expected sequence.
        expected: u64, /// found sequence.
        found: u64, },
    /// The `prev_hash` of a line did not match the digest of the line before.
    PrevHashMismatch { /// 1-based line number.
        line: u64, },
    /// A line's `sha256` did not match its recomputed chain input.
    DigestMismatch { /// 1-based line number.
        line: u64, },
}

impl fmt::Display for TapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TapeError::Io(m) => write!(f, "tape I/O error: {m}"),
            TapeError::MalformedLine { line } => write!(f, "tape line {line}: malformed JSONL"),
            TapeError::BadSeq { line, expected, found } => {
                write!(f, "tape line {line}: expected seq {expected}, found {found}")
            }
            TapeError::PrevHashMismatch { line } => {
                write!(f, "tape line {line}: prev_hash does not chain to the previous line")
            }
            TapeError::DigestMismatch { line } => {
                write!(f, "tape line {line}: sha256 does not match the line contents")
            }
        }
    }
}

impl std::error::Error for TapeError {}

/// The record just appended to a tape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TapeEntry {
    /// 1-based position in the tape.
    pub seq: u64,
    /// Unix seconds at append time.
    pub ts: i64,
    /// The measurement payload.
    pub measurement: Measurement,
    /// Digest of the previous line (`GENESIS_HASH` for the first).
    pub prev_hash: String,
    /// `sha256_hex` of the chain input for this entry.
    pub sha256: String,
}

/// An append-only witnessed tape backed by one JSONL file.
///
/// ```
/// use fleet_evidence::tape::{Measurement, Tape};
///
/// let dir = std::env::temp_dir().join(format!("fe-tape-demo-{}", std::process::id()));
/// let path = dir.join("tape.jsonl");
/// let mut tape = Tape::create(&path)?;
/// tape.record(&Measurement::new("evalue", "demo", "25.0"))?;
/// tape.record(&Measurement::new("verdict", "demo", "reject"))?;
/// assert_eq!(Tape::verify(&path)?, 2);
/// # let _ = std::fs::remove_dir_all(&dir);
/// # Ok::<(), fleet_evidence::tape::TapeError>(())
/// ```
pub struct Tape {
    path: PathBuf,
    last_seq: u64,
    last_hash: String,
}

impl Tape {
    /// Open an existing tape (or create it) and rewind to its tail.
    ///
    /// # Errors
    /// [`TapeError::Io`] if the file cannot be read; the other variants if an
    /// existing line is tampered or malformed — a damaged tape refuses to
    /// extend.
    pub fn open(path: impl AsRef<Path>) -> Result<Tape, TapeError> {
        let path = path.as_ref().to_path_buf();
        let mut tape = Tape {
            path,
            last_seq: 0,
            last_hash: GENESIS_HASH.to_string(),
        };
        tape.rewind()?;
        Ok(tape)
    }

    /// Like [`Tape::open`] but start a fresh tape, removing any existing file
    /// at this path.
    ///
    /// # Errors
    /// [`TapeError::Io`] on filesystem failure.
    pub fn create(path: impl AsRef<Path>) -> Result<Tape, TapeError> {
        let path = path.as_ref().to_path_buf();
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() && !dir.exists() {
                std::fs::create_dir_all(dir).map_err(|e| TapeError::Io(e.to_string()))?;
            }
        }
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| TapeError::Io(e.to_string()))?;
        }
        Tape::open(path)
    }

    /// The path this tape appends to.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Sequence number the next [`Tape::record`] will use.
    pub fn next_seq(&self) -> u64 {
        self.last_seq + 1
    }

    /// `prev_hash` the next record will chain from.
    pub fn head_hash(&self) -> &str {
        &self.last_hash
    }

    /// Append one witnessed record. The line is flushed before returning.
    ///
    /// # Errors
    /// [`TapeError::Io`] if the append fails.
    pub fn record(&mut self, measurement: &Measurement) -> Result<TapeEntry, TapeError> {
        let seq = self.last_seq + 1;
        let ts = unix_now();
        let entry = seal(seq, ts, measurement.clone(), &self.last_hash);
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| TapeError::Io(e.to_string()))?;
        writeln!(file, "{}", entry.to_line()).map_err(|e| TapeError::Io(e.to_string()))?;
        file.flush().map_err(|e| TapeError::Io(e.to_string()))?;
        self.last_seq = seq;
        self.last_hash = entry.sha256.clone();
        Ok(entry)
    }

    /// Recompute the chain over the whole file and return the record count.
    ///
    /// # Errors
    /// The first [`TapeError`] describing the first broken line.
    pub fn verify(path: impl AsRef<Path>) -> Result<u64, TapeError> {
        let mut text = String::new();
        std::fs::File::open(path.as_ref())
            .map_err(|e| TapeError::Io(e.to_string()))?
            .read_to_string(&mut text)
            .map_err(|e| TapeError::Io(e.to_string()))?;
        let mut prev_hash = GENESIS_HASH.to_string();
        let mut count = 0u64;
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let line_no = (i + 1) as u64;
            let entry = parse_line(line).ok_or(TapeError::MalformedLine { line: line_no })?;
            if entry.seq != count + 1 {
                return Err(TapeError::BadSeq { line: line_no, expected: count + 1, found: entry.seq });
            }
            if entry.prev_hash != prev_hash {
                return Err(TapeError::PrevHashMismatch { line: line_no });
            }
            let want = seal(entry.seq, entry.ts, entry.measurement.clone(), &entry.prev_hash);
            if want.sha256 != entry.sha256 {
                return Err(TapeError::DigestMismatch { line: line_no });
            }
            prev_hash = entry.sha256;
            count += 1;
        }
        Ok(count)
    }

    /// Read the tail state from the file without trusting digests beyond the
    /// chain fields (used by `open`; full validation is [`Tape::verify`]).
    fn rewind(&mut self) -> Result<(), TapeError> {
        let mut text = String::new();
        if self.path.exists() {
            std::fs::File::open(&self.path)
                .map_err(|e| TapeError::Io(e.to_string()))?
                .read_to_string(&mut text)
                .map_err(|e| TapeError::Io(e.to_string()))?;
        }
        let mut last: Option<TapeEntry> = None;
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let entry = parse_line(line)
                .ok_or_else(|| TapeError::MalformedLine { line: (i + 1) as u64 })?;
            last = Some(entry);
        }
        if let Some(e) = last {
            self.last_seq = e.seq;
            self.last_hash = e.sha256;
        }
        Ok(())
    }
}

impl TapeEntry {
    /// Render the JSONL line for this entry (fixed field order).
    pub fn to_line(&self) -> String {
        format!(
            "{{\"seq\":{},\"ts\":{},\"measurement\":{},\"prev_hash\":{},\"sha256\":{}}}",
            self.seq,
            self.ts,
            self.measurement.to_json(),
            json_str(&self.prev_hash),
            json_str(&self.sha256),
        )
    }
}

fn seal(seq: u64, ts: i64, measurement: Measurement, prev_hash: &str) -> TapeEntry {
    let input = Measurement::chain_input(seq, ts, &measurement.to_json(), prev_hash);
    let digest = sha256_hex(input.as_bytes());
    TapeEntry { seq, ts, measurement, prev_hash: prev_hash.to_string(), sha256: digest }
}

/// Minimal flat-JSONL parser for the fixed tape line shape.
fn parse_line(line: &str) -> Option<TapeEntry> {
    let seq = parse_num_field(line, "seq")?;
    let ts = parse_num_field(line, "ts")? as i64;
    let prev_hash = parse_str_field(line, "prev_hash")?;
    let sha256 = parse_str_field(line, "sha256")?;
    let mj = extract_object(line, "measurement")?;
    let measurement = parse_measurement(&mj)?;
    Some(TapeEntry { seq, ts, measurement, prev_hash, sha256 })
}

fn parse_measurement(mut s: &str) -> Option<Measurement> {
    s = s.trim();
    if !s.starts_with('{') || !s.ends_with('}') {
        return None;
    }
    let kind = parse_str_field(s, "kind")?;
    let subject = parse_str_field(s, "subject")?;
    let value = parse_str_field(s, "value")?;
    let note = parse_str_field(s, "note")?;
    Some(Measurement { kind, subject, value, note })
}

/// Extract the raw JSON object text following `"key":` up to its matching
/// closing brace (strings skipped, no nested-inside-string brace traps).
pub(crate) fn extract_object(hay: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":");
    let start = hay.find(&pat)? + pat.len();
    let rest = &hay[start..];
    if !rest.starts_with('{') {
        return None;
    }
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    for (i, b) in rest.bytes().enumerate() {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(rest[..=i].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_str_field(hay: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":\"");
    let start = hay.find(&pat)? + pat.len();
    let bytes = hay.as_bytes();
    let mut i = start;
    let mut out = String::new();
    loop {
        let b = *bytes.get(i)?;
        i += 1;
        match b {
            b'"' => return Some(out),
            b'\\' => {
                let e = *bytes.get(i)?;
                i += 1;
                match e {
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    _ => return None,
                }
            }
            _ => out.push(b as char),
        }
    }
}

fn parse_num_field(hay: &str, key: &str) -> Option<u64> {
    let pat = format!("\"{key}\":");
    let start = hay.find(&pat)? + pat.len();
    let rest = &hay[start..];
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '-'))?;
    let token = &rest[..end];
    if token.is_empty() {
        return None;
    }
    if token.starts_with('-') {
        token[1..].parse::<u64>().ok().map(|v| v.wrapping_neg())
    } else {
        token.parse::<u64>().ok()
    }
}

/// Encode a Rust string as a JSON string literal (the escaping half of a
/// minimal writer; used by tape and schema modules).
pub(crate) fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
