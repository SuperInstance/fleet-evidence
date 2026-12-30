//! `fleet-evidence` CLI: anytime-valid statistics with a witnessed tape.
//!
//! ```text
//! fleet-evidence demo   [--tape PATH]
//! fleet-evidence test   --data "x1,x2,…" [--null M] [--alt greater|less|two_sided]
//!                       [--bet grapa|plug_in] [--alpha A] [--tape PATH]
//! fleet-evidence monitor --data "e1,e2,…" [--alpha A] [--guard EPS] [--tape PATH]
//! fleet-evidence verify --tape PATH
//! ```
//!
//! `demo`/`test` print a `fleet-evidence/v1` e-value report, `monitor` a
//! `fleet-evidence/v1` decision report (both compact JSON on stdout), and
//! append a hash-chained line to the tape when `--tape` is given.
//! `verify` rewalks the chain and prints `tape OK (n lines)` or the first
//! broken line.

use fleet_evidence::{
    Alternative, Bet, ConfidenceSequence, DecisionReport, EValue, EvalueReport, MeanTest, Monitor,
    Report, Tape,
};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        usage();
        return ExitCode::SUCCESS;
    };
    let rest = &args[1..];
    let result = match cmd {
        "demo" => demo(rest),
        "test" => test_cmd(rest),
        "monitor" => monitor_cmd(rest),
        "verify" => verify_cmd(rest),
        "--version" | "-V" | "version" => {
            println!("fleet-evidence {}", env!("CARGO_PKG_VERSION"));
            Ok(None)
        }
        "--help" | "-h" | "help" => {
            usage();
            Ok(None)
        }
        other => fail(&format!("unknown command `{other}`")),
    };
    match result {
        Ok(Some(code)) => code,
        Ok(None) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn usage() {
    println!(
        "fleet-evidence {} — anytime-valid inference with a witnessed decision tape\n\n{}",
        env!("CARGO_PKG_VERSION"),
        "usage: fleet-evidence <demo|test|monitor|verify> [options]\n\n\
         \x20 demo    [--tape PATH]                 built-in fixture, prints a v1 e-value report\n\
         \x20 test    --data CSV [options]          betting test on [0,1] observations\n\
         \x20 monitor --data CSV [options]          monitor external e-values (verdict report)\n\
         \x20 verify  --tape PATH                   rewalk the tape's SHA-256 hash chain"
    );
}

fn fail(msg: &str) -> Result<Option<ExitCode>, String> {
    Err(msg.to_string())
}

/// Options are all `--name value` pairs; collected up front so order never
/// matters.
struct Opts {
    map: std::collections::BTreeMap<String, String>,
}

impl Opts {
    fn new(args: &[String]) -> Result<Opts, String> {
        let mut map = std::collections::BTreeMap::new();
        let mut i = 0;
        while i < args.len() {
            let key = args[i].clone();
            if !key.starts_with("--") {
                return Err(format!("unexpected argument `{key}`"));
            }
            let value = args
                .get(i + 1)
                .cloned()
                .ok_or_else(|| format!("{key} needs a value"))?;
            if map.insert(key.clone(), value).is_some() {
                return Err(format!("duplicate option {key}"));
            }
            i += 2;
        }
        Ok(Opts { map })
    }
    fn flag(&self, name: &str) -> Option<String> {
        self.map.get(name).cloned()
    }
    fn take(&self, name: &str) -> Result<String, String> {
        self.flag(name).ok_or_else(|| format!("missing required option {name}"))
    }
}

fn parse_f64s(csv: &str) -> Result<Vec<f64>, String> {
    csv.split(',')
        .map(|t| {
            t.trim()
                .parse::<f64>()
                .map_err(|_| format!("not a number: `{}`", t.trim()))
        })
        .collect()
}

fn parse_alt(s: &str) -> Result<Alternative, String> {
    match s {
        "greater" => Ok(Alternative::Greater),
        "less" => Ok(Alternative::Less),
        "two_sided" | "two" => Ok(Alternative::TwoSided),
        other => Err(format!("unknown alternative `{other}` (greater|less|two_sided)")),
    }
}

fn record(report: &Report, tape: &Option<PathBuf>) -> Result<(), String> {
    let Some(path) = tape else { return Ok(()) };
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() && !dir.exists() {
            std::fs::create_dir_all(dir).map_err(|e| format!("tape dir: {e}"))?;
        }
    }
    let mut t = Tape::open(path).map_err(|e| e.to_string())?;
    let entry = report.record(&mut t).map_err(|e| e.to_string())?;
    eprintln!(
        "taped: seq={} prev_hash={} sha256={}",
        entry.seq, entry.prev_hash, entry.sha256
    );
    Ok(())
}

fn demo(args: &[String]) -> Result<Option<ExitCode>, String> {
    let o = Opts::new(args)?;
    let tape = o.flag("--tape").map(PathBuf::from);
    let data = [
        0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0,
    ];
    run_test("demo-fixture", &data, 0.5, Alternative::Greater, Bet::Grapa, 0.05, tape)
        .map(|_| None)
}

fn test_cmd(args: &[String]) -> Result<Option<ExitCode>, String> {
    let o = Opts::new(args)?;
    let data = parse_f64s(&o.take("--data")?)?;
    let null = o
        .flag("--null")
        .map(|s| s.parse::<f64>().map_err(|_| "--null is not a number".to_string()))
        .transpose()?;
    let alt = o
        .flag("--alt")
        .map(|s| parse_alt(&s))
        .transpose()?
        .unwrap_or(Alternative::Greater);
    let bet = match o.flag("--bet").as_deref() {
        Some("plug_in") => Bet::PlugIn { alpha: 0.05 },
        Some("grapa") | None => Bet::Grapa,
        Some(other) => return Err(format!("unknown bet `{other}` (grapa|plug_in)")),
    };
    let alpha = o
        .flag("--alpha")
        .map(|s| s.parse::<f64>().map_err(|_| "--alpha is not a number".to_string()))
        .transpose()?;
    let subject = o.flag("--subject").unwrap_or_else(|| "cli-test".to_string());
    let tape = o.flag("--tape").map(PathBuf::from);
    let m = null.unwrap_or(0.5);
    let a = alpha.unwrap_or(0.05);
    run_test(&subject, &data, m, alt, bet, a, tape).map(|_| None)
}

fn run_test(
    subject: &str,
    data: &[f64],
    null: f64,
    alt: Alternative,
    bet: Bet,
    alpha: f64,
    tape: Option<PathBuf>,
) -> Result<(), String> {
    let mut test = MeanTest::with_options(null, alt, bet, 0.5).map_err(|e| e.to_string())?;
    let mut cs = ConfidenceSequence::new(alpha).map_err(|e| e.to_string())?;
    for &x in data {
        test.observe(x).map_err(|e| format!("observation {x}: {e}"))?;
        cs.update(x).map_err(|e| e.to_string())?;
    }
    let r = EvalueReport::from_run(subject, &test, &cs, alpha).map_err(|e| e.to_string())?;
    println!("{}", Report::Evalue(r.clone()).to_json());
    record(&Report::Evalue(r), &tape)
}

fn monitor_cmd(args: &[String]) -> Result<Option<ExitCode>, String> {
    let o = Opts::new(args)?;
    let es = parse_f64s(&o.take("--data")?)?;
    let alpha = o
        .flag("--alpha")
        .map(|s| s.parse::<f64>().map_err(|_| "--alpha is not a number".to_string()))
        .transpose()?;
    let guard = o
        .flag("--guard")
        .map(|s| s.parse::<f64>().map_err(|_| "--guard is not a number".to_string()))
        .transpose()?;
    let subject = o
        .flag("--subject")
        .unwrap_or_else(|| "cli-monitor".to_string());
    let tape = o.flag("--tape").map(PathBuf::from);
    let a = alpha.unwrap_or(0.05);
    let mut mon = Monitor::new(a).map_err(|e| e.to_string())?;
    let mut acc = EValue::ONE;
    for (i, &e) in es.iter().enumerate() {
        let ev = EValue::new(e).map_err(|err| format!("look {}: {err}", i + 1))?;
        // each incoming factor is replaced by its bet-capped version before
        // accumulating, so no single zero factor can kill the product
        acc = match guard {
            Some(eps) => EValue::from_ln(
                acc.ln() + ev.guarded(eps).map_err(|e| format!("look {}: {e}", i + 1))?.ln(),
            )
            .map_err(|e| format!("look {}: {e}", i + 1))?,
            None => EValue::product([acc, ev]),
        };
        mon.observe(acc);
    }
    let r = DecisionReport::from_monitor(&subject, &mon, guard);
    println!("{}", Report::Decision(r.clone()).to_json());
    record(&Report::Decision(r), &tape)?;
    Ok(None)
}

fn verify_cmd(args: &[String]) -> Result<Option<ExitCode>, String> {
    let o = Opts::new(args)?;
    let path = PathBuf::from(o.take("--tape")?);
    match Tape::verify(&path) {
        Ok(n) => {
            println!("tape OK ({n} lines)");
            Ok(None)
        }
        Err(e) => {
            println!("tape BROKEN: {e}");
            Ok(Some(ExitCode::FAILURE))
        }
    }
}
