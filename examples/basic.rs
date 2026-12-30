use fleet_evidence::{Alternative, Bet, ConfidenceSequence, EProcess, MeanTest, Monitor, Verdict};

fn main() -> Result<(), fleet_evidence::Error> {
    // 1. A bet you can check by hand. Null mean m = 0.5, fixed bet
    //    lambda = 1: each 1 multiplies wealth by 1 + 1*(1 - 0.5) = 1.5,
    //    each 0 by 1 + 1*(0 - 0.5) = 0.5.
    let mut hand = MeanTest::with_options(0.5, Alternative::Greater, Bet::Fixed(1.0), 0.5)?;
    let e = hand.observe_all(&[1.0, 1.0, 0.0, 1.0])?;
    assert!((e.value() - 1.6875).abs() < 1e-12); // 1.5 * 1.5 * 0.5 * 1.5
    println!("hand-checkable wealth: {}", e.value());

    // 2. Peek after every observation and stop the moment the evidence
    //    is strong enough. Pass rates of an agent: did each task succeed?
    let outcomes = [
        1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0,
        1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
    ];
    let mut test = MeanTest::new(0.5, Alternative::Greater)?; // H0: pass rate <= 50%
    let mut monitor = Monitor::new(0.05)?;
    let mut cs = ConfidenceSequence::new(0.05)?;
    for &x in &outcomes {
        test.observe(x)?;
        let interval = cs.update(x)?;
        if let Verdict::Reject { at } = monitor.observe(test.e_value()) {
            println!(
                "rejected H0 after {at} tasks: e = {:.2}, 95% CS for pass rate [{:.3}, {:.3}]",
                test.e_value().value(),
                interval.lower,
                interval.upper
            );
            break;
        }
    }
    assert!(monitor.rejected_at().is_some());
    Ok(())
}
