//! Append-only, hash-chained decision tape (JSONL) — **fleet canonical format**.
//!
//! The record shape, ordering, and digest are byte-compatible with the
//! fleet's Python witness kit (`tape.py` / `verify_tape.py`, see
//! `~/fleet-handoff/data/unoq-witness/`): one machine records with either
//! tool, the other verifies, and the chain re-walks identically.
//!
//! Each line is a compact JSON object with sorted keys:
//!
//! ```json
//! {"measurement":{"kind":"evalue","note":"","subject":"demo","value":"25.0"},"prev_hash":"000…0","seq":0,"sha256":"…","ts":1798400000}
//! ```
//!
//! The chain (identical to `tape.py`): `sha256` is SHA-256 over the
//! canonical JSON of `{seq, ts, measurement, prev_hash}` — sorted keys,
//! no whitespace, Python-style escaping — and `prev_hash` of record i is
//! the `sha256` of record i-1 (genesis = 64 '0' chars). `seq` is 0-based.
//! Any edit to a past record breaks every later link: tamper-evident.
//! Zero dependencies (see [`crate::sha256`]).

use crate::sha256::sha256_hex;
use std::fmt;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The `prev_hash` value used by the first entry of a tape (64 zeros, the
/// same genesis as the fleet `tape.py` — a 0.1.0 tape does not verify).
pub const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

// ---------------------------------------------------------------------------
// Minimal JSON value tree with Python-compatible canonical rendering.
// ---------------------------------------------------------------------------

/// A parsed JSON value. Numbers keep their JSON source token when they are
/// integers (Python round-trips ints exactly); floats are re-rendered the
/// way `json.dumps` does (shortest round-trip, always with a decimal
/// point). Exponent-form extremes (|value| >= 1e16 or denormal-scale) may
/// render differently from Python `repr` — real tape fields never reach
/// those ranges.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Int(String),
    Float(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
    /// Already-canonical JSON text to embed verbatim (seal/to_line only).
    Raw(String),
}

impl Json {
    pub(crate) fn as_u64(&self) -> Option<u64> {
        match self {
            Json::Int(s) => s.parse::<u64>().ok(),
            _ => None,
        }
    }
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    pub(crate) fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(pairs) => {
                let mut found = None;
                for (k, v) in pairs {
                    if k == key {
                        found = Some(v);
                    }
                }
                found
            }
            _ => None,
        }
    }

    /// `json.dumps(value, sort_keys=True, separators=(",", ":"))` with the
    /// default `ensure_ascii=True` escaping.
    pub(crate) fn to_canonical(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    fn write(&self, o: &mut String) {
        match self {
            Json::Null => o.push_str("null"),
            Json::Bool(b) => o.push_str(if *b { "true" } else { "false" }),
            Json::Int(s) => o.push_str(if s == "-0" { "0" } else { s }),
            Json::Float(f) => {
                if f.is_nan() {
                    o.push_str("NaN");
                } else if f.is_infinite() {
                    o.push_str(if *f > 0.0 { "Infinity" } else { "-Infinity" });
                } else {
                    let mut s = format!("{}", f); // Rust Display: shortest round-trip
                    // 0.1.2 (jb0-conformance-differential.md §3.1, canonical-vectors
                    // case 40): at an exact decimal midpoint between the two
                    // adjacent shortest forms Rust std rounds up (odd digit);
                    // ryū / CPython repr take the EVEN digit. Replaces the final
                    // significant digit only on true ties — an exact tie forces a
                    // fractional positional form, so s ends at that digit.
                    if let Some(d) = half_even_tie_digit(f.abs()) {
                        s.pop();
                        s.push((b'0' + d) as char);
                    }
                    o.push_str(&s);
                    if !s.contains('.') && !s.contains('e') && !s.contains('E') {
                        o.push_str(".0"); // Python repr keeps the decimal point
                    }
                }
            }
            Json::Str(s) => write_py_string(o, s),
            Json::Raw(s) => o.push_str(s),
            Json::Arr(items) => {
                o.push('[');
                for (i, it) in items.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    it.write(o);
                }
                o.push(']');
            }
            Json::Obj(pairs) => {
                let mut sorted: Vec<&(String, Json)> = pairs.iter().collect();
                sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes())); // UTF-8 byte order == code point order
                o.push('{');
                let mut first = true;
                let mut i = 0usize;
                while i < sorted.len() {
                    // Duplicate keys: Python dict semantics — later value wins.
                    while i + 1 < sorted.len() && sorted[i + 1].0 == sorted[i].0 {
                        i += 1;
                    }
                    if !first {
                        o.push(',');
                    }
                    first = false;
                    write_py_string(o, &sorted[i].0);
                    o.push(':');
                    sorted[i].1.write(o);
                    i += 1;
                }
                o.push('}');
            }
        }
    }
}

/// David Gay / ryū tie correction — same fix as fleet-cell 0.2.1
/// (`fleet-cell/src/json.rs::tie_even_digit`), ported for the Display-based
/// writer (jb0-conformance-differential.md §3.1: quilt canonical-vectors
/// case 40, added upstream by 971f9f1 2026-12-24).
///
/// For a positive finite double whose shortest round-trip form sits exactly at
/// the decimal midpoint between the two adjacent forms — e.g. the double
/// nearest `574536394552473.2` is exactly `574536394552473.25` — Rust std
/// rounds the half UP and Display/`{:e}` end in the odd digit, while ryū and
/// CPython `repr` round HALF TO EVEN and end in the even digit. Returns the
/// replacement final digit (always even, std's ± 1) for a true tie, None
/// otherwise. The midpoint test is exact and bignum-free: writing
/// `ax = m * 2^e2` with `m` odd, the decimal expansion terminates `den =
/// -(e2 + trailing_zeros(m))` places after the last significant digit, so the
/// tie fires iff `den == ndigits + 1 - decpt`; then exactly one even-digit
/// neighbor round-trips back to ax. Validated against CPython `repr()` on
/// 2.4M doubles (0 mismatches, /tmp/jb0-harness phase-1 run).
pub(crate) fn half_even_tie_digit(ax: f64) -> Option<u8> {
    if !(ax > 0.0) || !ax.is_finite() {
        return None;
    }
    let e = format!("{:e}", ax); // shortest round-trip: "d[.ddd]eEX"
    let (mant, exps) = e.split_once('e')?;
    let exp: i32 = exps.parse().ok()?;
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0').to_string();
    if digits.is_empty() {
        return None;
    }
    let decpt = exp + 1;
    let last = *digits.as_bytes().last().unwrap();
    if !matches!(last, b'1' | b'3' | b'5' | b'7' | b'9') {
        return None; // even final significant digit: std already matches repr
    }
    let d = (last - b'0') as i32;
    let bits = ax.to_bits();
    let raw_exp = ((bits >> 52) & 0x7ff) as i32;
    let (m, e2) = if raw_exp == 0 {
        (bits & ((1u64 << 52) - 1), -1074i32)
    } else {
        (bits | (1u64 << 52), raw_exp - 1075)
    };
    if m == 0 {
        return None;
    }
    let den = -(e2 + m.trailing_zeros() as i32);
    if den != digits.len() as i32 + 1 - decpt {
        return None; // not a midpoint: the shortest form is unique
    }
    let mut hits = 0usize;
    let mut pick = 0u8;
    for nd in [d - 1, d + 1] {
        if nd < 0 || nd > 9 {
            continue;
        }
        let mut cand = digits.clone();
        cand.pop();
        cand.push((b'0' + nd as u8) as char);
        if format!("{}e{}", cand, decpt - digits.len() as i32).parse::<f64>() == Ok(ax) {
            hits += 1;
            pick = nd as u8;
        }
    }
    if hits == 1 { Some(pick) } else { None } // ambiguous (never observed): keep std
}

/// `json.dumps` string encoding with ensure_ascii=True: ASCII printable
/// passes through, the six short escapes are kept, other control chars and
/// everything >= 0x7f become lowercase \uXXXX (non-BMP via surrogate pairs).
fn write_py_string(o: &mut String, s: &str) {
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\u{8}' => o.push_str("\\b"),
            '\u{c}' => o.push_str("\\f"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) < 0x7f => o.push(c),
            c if (c as u32) < 0x1_0000 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => {
                let v = c as u32 - 0x1_0000;
                o.push_str(&format!("\\u{:04x}\\u{:04x}", 0xD800 + (v >> 10), 0xDC00 + (v & 0x3FF)));
            }
        }
    }
    o.push('"');
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }
    fn value(&mut self) -> Option<Json> {
        self.ws();
        let c = *self.b.get(self.i)?;
        match c {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => self.string().map(Json::Str),
            b't' => self.lit("true").map(|()| Json::Bool(true)),
            b'f' => self.lit("false").map(|()| Json::Bool(false)),
            b'n' => self.lit("null").map(|()| Json::Null),
            b'N' => self.lit("NaN").map(|()| Json::Float(f64::NAN)),
            b'I' => self.lit("Infinity").map(|()| Json::Float(f64::INFINITY)),
            _ if c == b'-' || c.is_ascii_digit() => self.number(),
            _ => None,
        }
    }
    fn lit(&mut self, w: &str) -> Option<()> {
        if self.b[self.i..].starts_with(w.as_bytes()) {
            self.i += w.len();
            Some(())
        } else {
            None
        }
    }
    fn number(&mut self) -> Option<Json> {
        let start = self.i;
        if self.b.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            self.i += 1;
        }
        let mut is_float = false;
        if self.b.get(self.i) == Some(&b'.') {
            is_float = true;
            self.i += 1;
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        if matches!(self.b.get(self.i), Some(b'e') | Some(b'E')) {
            is_float = true;
            self.i += 1;
            if matches!(self.b.get(self.i), Some(b'+') | Some(b'-')) {
                self.i += 1;
            }
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        let tok = std::str::from_utf8(&self.b[start..self.i]).ok()?.to_string();
        if tok.is_empty() {
            return None;
        }
        if is_float {
            Some(Json::Float(tok.parse::<f64>().ok()?))
        } else {
            Some(Json::Int(tok))
        }
    }
    fn string(&mut self) -> Option<String> {
        if self.b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out = String::new();
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return Some(out),
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'u' => {
                            let cp = self.hex4()?;
                            if (0xD800..0xDC00).contains(&cp) {
                                if self.b.get(self.i) == Some(&b'\\') && self.b.get(self.i + 1) == Some(&b'u') {
                                    self.i += 2;
                                    let lo = self.hex4()?;
                                    if (0xDC00..0xE000).contains(&lo) {
                                        let v = 0x1_0000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                                        out.push(char::from_u32(v)?);
                                        continue;
                                    }
                                    out.push('\u{fffd}');
                                    continue;
                                }
                                out.push('\u{fffd}');
                            } else {
                                out.push(char::from_u32(cp)?);
                            }
                        }
                        _ => return None,
                    }
                }
                c if c < 0x20 => return None,
                _ => {
                    let seq_start = self.i - 1;
                    let len = if c < 0x80 { 1 } else if c >> 5 == 0b110 { 2 } else if c >> 4 == 0b1110 { 3 } else { 4 };
                    self.i += len - 1;
                    out.push_str(std::str::from_utf8(&self.b[seq_start..self.i]).ok()?);
                }
            }
        }
    }
    fn hex4(&mut self) -> Option<u32> {
        if self.i + 4 > self.b.len() {
            return None;
        }
        let s = std::str::from_utf8(&self.b[self.i..self.i + 4]).ok()?;
        let v = u32::from_str_radix(s, 16).ok()?;
        self.i += 4;
        Some(v)
    }
    fn array(&mut self) -> Option<Json> {
        self.i += 1; // '['
        let mut items = Vec::new();
        self.ws();
        if self.b.get(self.i) == Some(&b']') {
            self.i += 1;
            return Some(Json::Arr(items));
        }
        loop {
            items.push(self.value()?);
            self.ws();
            match self.b.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return Some(Json::Arr(items));
                }
                _ => return None,
            }
        }
    }
    fn object(&mut self) -> Option<Json> {
        self.i += 1; // '{'
        let mut pairs = Vec::new();
        self.ws();
        if self.b.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Some(Json::Obj(pairs));
        }
        loop {
            self.ws();
            let k = self.string()?;
            self.ws();
            if self.b.get(self.i) != Some(&b':') {
                return None;
            }
            self.i += 1;
            let v = self.value()?;
            pairs.push((k, v));
            self.ws();
            match self.b.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return Some(Json::Obj(pairs));
                }
                _ => return None,
            }
        }
    }
}

/// Parse JSON text into the canonical form `verify_tape.py` would hash:
/// sorted keys, compact separators, Python escaping.
///
/// # Errors
/// [`TapeError::MalformedLine`] when the text is not valid JSON.
pub fn canonical_json(text: &str) -> Result<String, TapeError> {
    let mut p = P { b: text.as_bytes(), i: 0 };
    let v = p.value().ok_or(TapeError::MalformedLine { line: 0 })?;
    p.ws();
    if p.i != p.b.len() {
        return Err(TapeError::MalformedLine { line: 0 });
    }
    Ok(v.to_canonical())
}

/// SHA-256 hex of the canonical JSON of `text` — the fleet record-hash step.
///
/// # Errors
/// See [`canonical_json`].
pub fn record_hash(text: &str) -> Result<String, TapeError> {
    Ok(sha256_hex(canonical_json(text)?.as_bytes()))
}

// ---------------------------------------------------------------------------
// Tape records
// ---------------------------------------------------------------------------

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

    /// Canonical JSON for this measurement (keys sorted exactly as the
    /// fleet `tape.py` renders them: kind, note, subject, value).
    pub fn to_json(&self) -> String {
        Json::Obj(vec![
            ("kind".into(), Json::Str(self.kind.clone())),
            ("note".into(), Json::Str(self.note.clone())),
            ("subject".into(), Json::Str(self.subject.clone())),
            ("value".into(), Json::Str(self.value.clone())),
        ])
        .to_canonical()
    }
}

/// Errors from writing or verifying a tape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TapeError {
    /// The tape path could not be read or written (OS error text included).
    Io(String),
    /// A line was not valid JSONL / not an object / missing tape fields.
    MalformedLine { /// 1-based line number.
        line: u64, },
    /// The sequence counter skipped or repeated (canonical tapes start at seq 0).
    BadSeq { /// 1-based line number.
        line: u64, /// expected sequence.
        expected: u64, /// found sequence.
        found: u64, },
    /// The `prev_hash` of a line did not chain to the digest of the line before.
    PrevHashMismatch { /// 1-based line number.
        line: u64, },
    /// A line's `sha256` did not match the canonical hash of its fields.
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
    /// 0-based position in the tape (fleet `tape.py` convention).
    pub seq: u64,
    /// Unix seconds at append time.
    pub ts: i64,
    /// The measurement payload.
    pub measurement: Measurement,
    /// Digest of the previous line ([`GENESIS_HASH`] for the first).
    pub prev_hash: String,
    /// SHA-256 hex over the canonical JSON of `{seq, ts, measurement, prev_hash}`.
    pub sha256: String,
}

impl TapeEntry {
    /// Render the JSONL line for this entry — canonical form: compact, keys
    /// sorted exactly as `json.dumps(..., sort_keys=True)` emits them
    /// (measurement, prev_hash, seq, sha256, ts).
    pub fn to_line(&self) -> String {
        Json::Obj(vec![
            ("seq".into(), Json::Int(self.seq.to_string())),
            ("ts".into(), Json::Int(self.ts.to_string())),
            ("measurement".into(), Json::Raw(self.measurement.to_json())),
            ("prev_hash".into(), Json::Str(self.prev_hash.clone())),
            ("sha256".into(), Json::Str(self.sha256.clone())),
        ])
        .to_canonical()
    }
}

fn seal(seq: u64, ts: i64, measurement: Measurement, prev_hash: &str) -> TapeEntry {
    let fields = Json::Obj(vec![
        ("seq".into(), Json::Int(seq.to_string())),
        ("ts".into(), Json::Int(ts.to_string())),
        ("measurement".into(), Json::Raw(measurement.to_json())),
        ("prev_hash".into(), Json::Str(prev_hash.to_string())),
    ])
    .to_canonical();
    let sha256 = sha256_hex(fields.as_bytes());
    TapeEntry { seq, ts, measurement, prev_hash: prev_hash.to_string(), sha256 }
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
    next: u64,
    last_hash: String,
}

impl Tape {
    /// Open an existing tape (or create it) and rewind to its tail. A tape
    /// produced by the fleet `tape.py` opens and extends seamlessly.
    ///
    /// # Errors
    /// [`TapeError::Io`] if the file cannot be read; the other variants if an
    /// existing line is malformed — a damaged tape refuses to extend.
    pub fn open(path: impl AsRef<Path>) -> Result<Tape, TapeError> {
        let path = path.as_ref().to_path_buf();
        let mut tape = Tape { path, next: 0, last_hash: GENESIS_HASH.to_string() };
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

    /// Sequence number the next [`Tape::record`] will use (0-based).
    pub fn next_seq(&self) -> u64 {
        self.next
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
        let seq = self.next;
        let ts = unix_now();
        let entry = seal(seq, ts, measurement.clone(), &self.last_hash);
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| TapeError::Io(e.to_string()))?;
        writeln!(file, "{}", entry.to_line()).map_err(|e| TapeError::Io(e.to_string()))?;
        file.flush().map_err(|e| TapeError::Io(e.to_string()))?;
        self.next = seq + 1;
        self.last_hash = entry.sha256.clone();
        Ok(entry)
    }

    /// Re-walk the chain over the whole file (same rules as `verify_tape.py`:
    /// 0-based seq, 64-zero genesis, digest over the canonical
    /// `{seq, ts, measurement, prev_hash}`) and return the record count.
    ///
    /// # Errors
    /// The first [`TapeError`] describing the first broken line.
    pub fn verify(path: impl AsRef<Path>) -> Result<u64, TapeError> {
        let mut text = String::new();
        std::fs::File::open(path.as_ref())
            .map_err(|e| TapeError::Io(e.to_string()))?
            .read_to_string(&mut text)
            .map_err(|e| TapeError::Io(e.to_string()))?;
        Self::verify_text(&text)
    }

    /// Same re-walk as [`Tape::verify`] over in-memory JSONL text.
    pub(crate) fn verify_text(text: &str) -> Result<u64, TapeError> {
        let mut prev_hash = GENESIS_HASH.to_string();
        let mut count = 0u64;
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let line_no = (i + 1) as u64;
            let rec = parse_object(line).ok_or(TapeError::MalformedLine { line: line_no })?;
            for k in ["seq", "ts", "measurement", "prev_hash", "sha256"] {
                if rec.get(k).is_none() {
                    return Err(TapeError::MalformedLine { line: line_no });
                }
            }
            let seq = rec.get("seq").and_then(Json::as_u64).ok_or(TapeError::MalformedLine { line: line_no })?;
            if !matches!(rec.get("ts"), Some(Json::Int(_)) | Some(Json::Float(_))) {
                return Err(TapeError::MalformedLine { line: line_no });
            }
            let prev = rec.get("prev_hash").and_then(Json::as_str).ok_or(TapeError::MalformedLine { line: line_no })?;
            let sha = rec.get("sha256").and_then(Json::as_str).ok_or(TapeError::MalformedLine { line: line_no })?;
            if seq != count {
                return Err(TapeError::BadSeq { line: line_no, expected: count, found: seq });
            }
            if prev != prev_hash {
                return Err(TapeError::PrevHashMismatch { line: line_no });
            }
            // verify_tape.py re-serializes from the parsed values, so rebuild
            // the hash pre-image from the DOM, not the raw line text.
            let fields = Json::Obj(vec![
                ("seq".into(), rec.get("seq").cloned().expect("checked")),
                ("ts".into(), rec.get("ts").cloned().expect("checked")),
                ("measurement".into(), rec.get("measurement").cloned().expect("checked")),
                ("prev_hash".into(), rec.get("prev_hash").cloned().expect("checked")),
            ])
            .to_canonical();
            if sha256_hex(fields.as_bytes()) != sha {
                return Err(TapeError::DigestMismatch { line: line_no });
            }
            prev_hash = sha.to_string();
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
        let mut last: Option<Json> = None;
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let rec = parse_object(line).ok_or(TapeError::MalformedLine { line: (i + 1) as u64 })?;
            last = Some(rec);
        }
        if let Some(rec) = last {
            self.next = rec.get("seq").and_then(Json::as_u64).map(|s| s + 1).unwrap_or(0);
            self.last_hash = rec
                .get("sha256")
                .and_then(Json::as_str)
                .unwrap_or(GENESIS_HASH)
                .to_string();
        }
        Ok(())
    }
}

fn parse_object(line: &str) -> Option<Json> {
    let mut p = P { b: line.as_bytes(), i: 0 };
    let v = p.value()?;
    p.ws();
    if p.i != p.b.len() || !matches!(v, Json::Obj(_)) {
        return None;
    }
    Some(v)
}

/// Encode a Rust string as a JSON string literal (the escaping half of a
/// minimal writer; used by the schema module for v1 reports — the tape
/// module itself uses the Python-compatible canonical writer).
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

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
