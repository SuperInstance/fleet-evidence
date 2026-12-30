// Compile-verified copy of the CONTRACT.md example.
fn main() {
    use fleet_evidence::{Alternative, ConfidenceSequence, EProcess, MeanTest};
    let mut test = MeanTest::new(0.5, Alternative::Greater).unwrap();
    let mut cs = ConfidenceSequence::new(0.05).unwrap();
    for &x in &[1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0] {
        test.observe(x).unwrap();
        cs.update(x).unwrap();
    }
    assert!(test.e_value().value() > 1.0); // evidence for mean > 0.5, peek-safe
    assert!(cs.running().contains(0.8)); // time-uniform interval still wide
}
