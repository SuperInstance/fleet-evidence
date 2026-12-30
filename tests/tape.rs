//! Witness-tape behaviour: chain, append-only growth, tamper detection.

use fleet_evidence::tape::{Measurement, Tape, TapeError, GENESIS_HASH};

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
    assert_eq!(tape.next_seq(), 1);
    assert_eq!(tape.head_hash(), GENESIS_HASH);
    let e1 = tape
        .record(&Measurement::new("evalue", "t1", "25.0"))
        .unwrap();
    assert_eq!(e1.seq, 1);
    assert_eq!(e1.prev_hash, GENESIS_HASH);
    assert_eq!(e1.sha256.len(), 64);
    let e2 = tape
        .record(&Measurement::new("verdict", "t1", "reject"))
        .unwrap();
    assert_eq!(e2.seq, 2);
    assert_eq!(e2.prev_hash, e1.sha256);
    assert_eq!(Tape::verify(&path).unwrap(), 2);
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
        assert_eq!(t.next_seq(), 2);
        let e = t.record(&Measurement::new("b", "s", "2")).unwrap();
        assert_eq!(e.seq, 2);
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
    // drop the middle line and renumber nothing: seq jumps 1 -> 3
    std::fs::write(&path, format!("{}\n{}\n", lines[0], lines[2])).unwrap();
    match Tape::verify(&path) {
        Err(TapeError::BadSeq { line: 2, expected: 2, found: 3 }) => {}
        other => panic!("expected bad seq on line 2, got {other:?}"),
    }
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn measurement_json_escapes() {
    let mut m = Measurement::new("note", "a\"b", "1");
    m.note = "line1\nline2\\tab".to_string();
    let j = m.to_json();
    assert!(j.contains("a\\\"b"), "{j}");
    assert!(j.contains("line1\\nline2\\\\tab"), "{j}");
    // round-trips through the line parser
    let path = tmp("esc");
    let mut t = Tape::create(&path).unwrap();
    t.record(&m).unwrap();
    assert_eq!(Tape::verify(&path).unwrap(), 1);
    let back = Tape::open(&path).unwrap();
    assert_eq!(back.head_hash(), t.head_hash());
    std::fs::remove_file(&path).unwrap();
}
