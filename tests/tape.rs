//! Witness-tape behaviour: canonical chain, append-only growth, tamper detection,
//! and byte-level agreement with the fleet `tape.py` convention.

use fleet_evidence::tape::{Measurement, Tape, TapeEntry, TapeError, GENESIS_HASH};

fn tmp(name: &str) -> std::path::PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("fe-test-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_file(&p);
    p
}

#[test]
fn empty_head_and_genesis_chain() {
    let path = tmp("genesis");
    let mut tape = Tape::create(&path).unwrap();
    assert_eq!(tape.next_seq(), 0);
    assert_eq!(tape.head_hash(), GENESIS_HASH);
    assert_eq!(GENESIS_HASH, "0".repeat(64));
    let e1 = tape
        .record(&Measurement::new("evalue", "t1", "25.0"))
        .unwrap();
    assert_eq!(e1.seq, 0);
    assert_eq!(e1.prev_hash, GENESIS_HASH);
    assert_eq!(e1.sha256.len(), 64);
    let e2 = tape
        .record(&Measurement::new("verdict", "t1", "reject"))
        .unwrap();
    assert_eq!(e2.seq, 1);
    assert_eq!(e2.prev_hash, e1.sha256);
    assert_eq!(Tape::verify(&path).unwrap(), 2);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn line_is_canonical_sorted_key_json() {
    // Field order exactly as json.dumps(sort_keys=True):
    // measurement, prev_hash, seq, sha256, ts.
    let path = tmp("order");
    let mut tape = Tape::create(&path).unwrap();
    let e = tape.record(&Measurement::new("evalue", "ord", "1.5")).unwrap();
    let line = e.to_line();
    let m = line.find("\"measurement\"").unwrap();
    let p = line.find("\"prev_hash\"").unwrap();
    let s = line.find("\"seq\"").unwrap();
    let h = line.find("\"sha256\"").unwrap();
    let t = line.find("\"ts\"").unwrap();
    assert!(m < p && p < s && s < h && h < t, "{line}");
    assert!(!line.contains(": ") && !line.contains(", "), "compact separators: {line}");
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn golden_vector_from_tape_py() {
    // Both lines were produced once with the fleet reference implementation
    // (hashlib.sha256 over json.dumps(fields, sort_keys=True,
    // separators=(",", ":")) for seq=0/1, ts=1798700000/1798700001).
    let l1 = "{\"measurement\":{\"kind\":\"evalue\",\"note\":\"\",\"subject\":\"golden\",\"value\":\"25.0\"},\"prev_hash\":\"0000000000000000000000000000000000000000000000000000000000000000\",\"seq\":0,\"sha256\":\"9e8d89dec1933412efc6cc95742a2d5382b9545b25b2a3e790490a8d64dc462c\",\"ts\":1798700000}";
    let l2 = "{\"measurement\":{\"kind\":\"verdict\",\"note\":\"\",\"subject\":\"golden\",\"value\":\"reject\"},\"prev_hash\":\"9e8d89dec1933412efc6cc95742a2d5382b9545b25b2a3e790490a8d64dc462c\",\"seq\":1,\"sha256\":\"46b410daa5823d9d9065227a68ba069a35d64c06ce9d61801c2aeb9ec1daaba7\",\"ts\":1798700001}";
    let path = tmp("golden");
    std::fs::write(&path, format!("{l1}\n{l2}\n")).unwrap();
    assert_eq!(Tape::verify(&path).unwrap(), 2);
    // A TapeEntry with the same fields must render the identical line text.
    let mut m1 = Measurement::new("evalue", "golden", "25.0");
    m1.note = String::new();
    let e = TapeEntry {
        seq: 0,
        ts: 1798700000,
        measurement: m1,
        prev_hash: GENESIS_HASH.to_string(),
        sha256: "9e8d89dec1933412efc6cc95742a2d5382b9545b25b2a3e790490a8d64dc462c".to_string(),
    };
    assert_eq!(e.to_line(), l1);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn tape_reopens_and_extends_from_tail() {
    let path = tmp("reopen");
    {
        let mut t = Tape::create(&path).unwrap();
        t.record(&Measurement::new("a", "s", "1")).unwrap();
    }
    {
        let mut t = Tape::open(&path).unwrap();
        assert_eq!(t.next_seq(), 1);
        let e = t.record(&Measurement::new("b", "s", "2")).unwrap();
        assert_eq!(e.seq, 1);
    }
    assert_eq!(Tape::verify(&path).unwrap(), 2);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn tampered_payload_breaks_digest() {
    let path = tmp("tamper");
    {
        let mut t = Tape::create(&path).unwrap();
        t.record(&Measurement::new("evalue", "s", "25.0")).unwrap();
        t.record(&Measurement::new("evalue", "s", "30.0")).unwrap();
    }
    let text = std::fs::read_to_string(&path).unwrap();
    let forged = text.replace("25.0", "99.0");
    assert_ne!(forged, text);
    std::fs::write(&path, forged).unwrap();
    match Tape::verify(&path) {
        Err(TapeError::DigestMismatch { line: 1 }) => {}
        other => panic!("expected digest mismatch on line 1, got {other:?}"),
    }
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn dropped_line_breaks_chain() {
    let path = tmp("drop");
    {
        let mut t = Tape::create(&path).unwrap();
        t.record(&Measurement::new("evalue", "s", "1")).unwrap();
        t.record(&Measurement::new("evalue", "s", "2")).unwrap();
        t.record(&Measurement::new("evalue", "s", "3")).unwrap();
    }
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    // drop the middle line and renumber nothing: seq jumps 0 -> 2
    std::fs::write(&path, format!("{}\n{}\n", lines[0], lines[2])).unwrap();
    match Tape::verify(&path) {
        Err(TapeError::BadSeq { line: 2, expected: 1, found: 2 }) => {}
        other => panic!("expected bad seq on line 2, got {other:?}"),
    }
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn measurement_json_escapes() {
    let mut m = Measurement::new("note", "a\"b", "1");
    m.note = "line1\nline2\\tab café".to_string();
    let j = m.to_json();
    assert!(j.contains("a\\\"b"), "{j}");
    assert!(j.contains("line1\\nline2\\\\tab"), "{j}");
    assert!(j.contains("\\u00e9"), "python ensure_ascii escaping: {j}");
    // round-trips through the canonical chain
    let path = tmp("esc");
    let mut t = Tape::create(&path).unwrap();
    t.record(&m).unwrap();
    assert_eq!(Tape::verify(&path).unwrap(), 1);
    let back = Tape::open(&path).unwrap();
    assert_eq!(back.head_hash(), t.head_hash());
    std::fs::remove_file(&path).unwrap();
}
