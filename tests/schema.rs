//! `fleet-evidence/v1` report shape and tape sealing.

use fleet_evidence::schema::{DecisionReport, EvalueReport, Report, SCHEMA_TAG};
use fleet_evidence::tape::Tape;
use fleet_evidence::{Alternative, Bet, ConfidenceSequence, MeanTest, Monitor, EValue};

fn sample_run() -> EvalueReport {
    let mut test = MeanTest::with_options(0.5, Alternative::Greater, Bet::Grapa, 0.5).unwrap();
    let mut cs = ConfidenceSequence::new(0.05).unwrap();
    for &x in &[1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0] {
        test.observe(x).unwrap();
        cs.update(x).unwrap();
    }
    EvalueReport::from_run("schema-test", &test, &cs, 0.05).unwrap()
}

#[test]
fn evalue_report_is_stable_json_with_expected_fields() {
    let json = Report::Evalue(sample_run()).to_json();
    assert!(json.starts_with("{\"schema\":\"fleet-evidence/v1\",\"report\":\"evalue\""), "{json}");
    for key in [
        "\"crate\":{\"name\":\"fleet-evidence\",\"version\":",
        "\"subject\":\"schema-test\"",
        "\"test\":{\"null_mean\":0.5,\"alternative\":\"greater\",\"bet\":\"grapa\",\"max_fraction\":0.5}",
        "\"steps\":10",
        "\"e_value\":",
        "\"e_value_ln\":",
        "\"anytime_p_value\":",
        "\"decision\":{\"alpha\":0.05,\"threshold\":20",
        "\"confidence_sequence\":{\"alpha\":0.05,\"lower\":",
    ] {
        assert!(json.contains(key), "missing {key} in {json}");
    }
    assert!(json.ends_with('}'));
    assert_eq!(SCHEMA_TAG, "fleet-evidence/v1");
}

#[test]
fn decision_report_records_verdict_and_guard() {
    let mut mon = Monitor::new(0.05).unwrap();
    for e in [3.0, 0.5, 25.0] {
        mon.observe(EValue::new(e).unwrap());
    }
    let r = DecisionReport::from_monitor("mon", &mon, Some(0.0089));
    let json = Report::Decision(r).to_json();
    assert!(json.starts_with("{\"schema\":\"fleet-evidence/v1\",\"report\":\"decision\""), "{json}");
    assert!(json.contains("\"rejects\":true"), "{json}");
    assert!(json.contains("\"rejected_at\":3"), "{json}");
    assert!(json.contains("\"guard_eps\":0.0088999999999999998") || json.contains("\"guard_eps\":0.0089"), "{json}");
}

#[test]
fn report_sealed_on_tape_round_trips() {
    let mut p = std::env::temp_dir();
    p.push(format!("fe-test-schema-{}.jsonl", std::process::id()));
    let _ = std::fs::remove_file(&p);
    let report = Report::Evalue(sample_run());
    {
        let mut tape = Tape::create(&p).unwrap();
        let entry = report.record(&mut tape).unwrap();
        let line = entry.to_line();
        assert!(report.matches_tape_line(&line));
    }
    assert_eq!(Tape::verify(&p).unwrap(), 1);
    let line = std::fs::read_to_string(&p).unwrap().lines().next().unwrap().to_string();
    assert!(report.matches_tape_line(&line));
    std::fs::remove_file(&p).unwrap();
}

#[test]
fn numbers_render_json_finite() {
    // an empty run: e = 1, ln = 0, p = 1
    let test = MeanTest::with_options(0.5, Alternative::Greater, Bet::PlugIn { alpha: 0.05 }, 0.5).unwrap();
    let cs = ConfidenceSequence::new(0.05).unwrap();
    let r = EvalueReport::from_run("zero", &test, &cs, 0.05).unwrap();
    let json = Report::Evalue(r).to_json();
    assert!(json.contains("\"steps\":0"), "{json}");
    assert!(json.contains("\"e_value\":1"), "{json}");
    assert!(!json.contains("nan") && !json.contains("inf"), "{json}");
}
