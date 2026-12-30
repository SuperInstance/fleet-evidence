//! End-to-end CLI smoke: demo prints a v1 report; verify catches a broken tape.

use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_fleet-evidence")
}

fn run(args: &[&str]) -> (String, String, bool) {
    let out = Command::new(bin()).args(args).output().expect("cli runs");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.success(),
    )
}

#[test]
fn demo_prints_v1_report_and_tapes_when_asked() {
    let mut p = std::env::temp_dir();
    p.push(format!("fe-test-cli-{}.jsonl", std::process::id()));
    let _ = std::fs::remove_file(&p);
    let (stdout, stderr, ok) = run(&["demo", "--tape", p.to_str().unwrap()]);
    assert!(ok, "stderr: {stderr}");
    assert!(stdout.starts_with("{\"schema\":\"fleet-evidence/v1\""), "{stdout}");
    assert!(stderr.contains("taped: seq=0"), "{stderr}");
    let (v_out, _, v_ok) = run(&["verify", "--tape", p.to_str().unwrap()]);
    assert!(v_ok && v_out.trim_end() == "tape OK (1 lines)", "{v_out}");
    std::fs::remove_file(&p).unwrap();
}

#[test]
fn verify_detects_tampering() {
    let mut p = std::env::temp_dir();
    p.push(format!("fe-test-cli-tamper-{}.jsonl", std::process::id()));
    let _ = std::fs::remove_file(&p);
    run(&["monitor", "--data", "3,25,4", "--tape", p.to_str().unwrap()]);
    let text = std::fs::read_to_string(&p).expect("tape exists");
    let forged = text.replace(
        "\"prev_hash\":\"0000000000000000000000000000000000000000000000000000000000000000\",",
        "\"prev_hash\":\"ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff\",",
    );
    assert_ne!(forged, text, "tamper target missing");
    std::fs::write(&p, forged).unwrap();
    let (v_out, _, v_ok) = run(&["verify", "--tape", p.to_str().unwrap()]);
    assert!(!v_ok, "tampered tape must fail");
    assert!(v_out.starts_with("tape BROKEN:"), "{v_out}");
    std::fs::remove_file(&p).unwrap();
}

#[test]
fn test_cmd_accepts_explicit_data() {
    let (stdout, stderr, ok) = run(&[
        "test",
        "--data",
        "1,1,0,1,1,1,0,1,1,1",
        "--null", "0.5",
        "--alt", "greater",
        "--alpha", "0.05",
    ]);
    assert!(ok, "stderr: {stderr}");
    assert!(stdout.contains("\"report\":\"evalue\""), "{stdout}");
    assert!(stdout.contains("\"steps\":10"), "{stdout}");
}
