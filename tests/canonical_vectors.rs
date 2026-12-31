//! Golden regression table for the canonical writer — quilt's published vectors,
//! embedded as TEST DATA ONLY (the quilt repo is NOT a dependency).
//!
//! Provenance (read-only source): `~/cartography-verify/quilt-rust/compat/
//! canonical-vectors.json` (spec quilt-canonical-vectors/1, checkout HEAD
//! d60ded2 2026-10-19, 40 cases) — those 40 are byte-identical in upstream
//! main 971f9f1 (2026-12-24), which adds cases 40-42: the round-half-even TIE
//! vector (jb0-conformance-differential.md §3.1 — std `{:e}`/Display emitted
//! `574536394552473.3` there; ryū/CPython-repr/quilt take the even
//! `574536394552473.2`) and two sealed-entry bodies (`expected` written-null
//! vs absent — those must hash differently). `want` embeds quilt's expected
//! canonical string; `got` pins THIS writer's output byte-for-byte at 0.1.2;
//! `conforms` records agreement with `want`.
//!
//! Non-conforming rows are the documented KNOWN-LIMIT classes of
//! jb0-conformance-differential.md §2.1/§3.2/§3.3 — Python-repr exponent-band
//! spelling (e.g. `1e-06` vs ryū `1e-6`, the kk=-4 band), non-ASCII escaping
//! and the exponent-form positional caveat (source-documented) — deliberately UNCHANGED by the tie fix. Any change to a `got` line
//! here is a tape-format compatibility break and needs a decided release,
//! not a drive-by edit.

use fleet_evidence::tape::canonical_json;

fn canon(t: &str) -> String {
    canonical_json(t).unwrap()
}

struct Case {
    name: &'static str,
    input: &'static str,
    want: &'static str,
    got: &'static str,
    conforms: bool,
}

const CASES: &[Case] = &[
    Case {
        name: "int renders as an int",
        input: "40",
        want: "40",
        got: "40",
        conforms: true,
    },
    Case {
        name: "float renders with its marker (the spec's named hazard)",
        input: "40.0",
        want: "40.0",
        got: "40.0",
        conforms: true,
    },
    Case {
        name: "int and float are NOT the same value",
        input: "[40,40.0]",
        want: "[40,40.0]",
        got: "[40,40.0]",
        conforms: true,
    },
    Case {
        name: "negative zero",
        input: "-0.0",
        want: "-0.0",
        got: "-0.0",
        conforms: true,
    },
    Case {
        name: "zero",
        input: "0.0",
        want: "0.0",
        got: "0.0",
        conforms: true,
    },
    Case {
        name: "the low exponent-form boundary: kk = -5, still an exponent",
        input: "1e-6",
        want: "1e-6",
        got: "0.000001",
        conforms: false,
    },
    Case {
        name: "a float well inside the exponent form",
        input: "1e-7",
        want: "1e-7",
        got: "0.0000001",
        conforms: false,
    },
    Case {
        name: "the high exponent-form boundary: kk = 17",
        input: "1e+16",
        want: "1e+16",
        got: "10000000000000000.0",
        conforms: false,
    },
    Case {
        name: "a large float, kk = 22",
        input: "1e+21",
        want: "1e+21",
        got: "1000000000000000000000.0",
        conforms: false,
    },
    Case {
        name: "a shortest-round-trip float with 16 significant digits",
        input: "333333333.3333333",
        want: "333333333.3333333",
        got: "333333333.3333333",
        conforms: true,
    },
    Case {
        name: "a negative float",
        input: "-1.5",
        want: "-1.5",
        got: "-1.5",
        conforms: true,
    },
    Case {
        name: "keys sorted, not insertion order",
        input: "{\"C\":3,\"a\":2,\"b\":1}",
        want: "{\"C\":3,\"a\":2,\"b\":1}",
        got: "{\"C\":3,\"a\":2,\"b\":1}",
        conforms: true,
    },
    Case {
        name: "the astral-plane keys (UTF-8 byte order)",
        input: "{\"\":\"B\",\"𐀀\":\"A\"}",
        want: "{\"\":\"B\",\"𐀀\":\"A\"}",
        got: "{\"\\ue000\":\"B\",\"\\ud800\\udc00\":\"A\"}",
        conforms: false,
    },
    Case {
        name: "nested objects sort at every level",
        input: "{\"a\":[3,{\"p\":2,\"q\":1}],\"z\":{\"x\":2,\"y\":1}}",
        want: "{\"a\":[3,{\"p\":2,\"q\":1}],\"z\":{\"x\":2,\"y\":1}}",
        got: "{\"a\":[3,{\"p\":2,\"q\":1}],\"z\":{\"x\":2,\"y\":1}}",
        conforms: true,
    },
    Case {
        name: "null, true and false",
        input: "[null,true,false]",
        want: "[null,true,false]",
        got: "[null,true,false]",
        conforms: true,
    },
    Case {
        name: "an empty object and an empty array",
        input: "[{},[]]",
        want: "[{},[]]",
        got: "[{},[]]",
        conforms: true,
    },
    Case {
        name: "strings escape the standard way",
        input: "[\"quote\\\" back\\\\ tab\\t newline\\n\"]",
        want: "[\"quote\\\" back\\\\ tab\\t newline\\n\"]",
        got: "[\"quote\\\" back\\\\ tab\\t newline\\n\"]",
        conforms: true,
    },
    Case {
        name: "non-ASCII is NOT escaped",
        input: "\"café 中文\"",
        want: "\"café 中文\"",
        got: "\"caf\\u00e9 \\u4e2d\\u6587\"",
        conforms: false,
    },
    Case {
        name: "a big integer stays exact",
        input: "9007199254740993",
        want: "9007199254740993",
        got: "9007199254740993",
        conforms: true,
    },
    Case {
        name: "a big integer and its float neighbour are different values",
        input: "[9007199254740993,9007199254740992.0]",
        want: "[9007199254740993,9007199254740992.0]",
        got: "[9007199254740993,9007199254740992.0]",
        conforms: true,
    },
    Case {
        name: "deep nesting",
        input: "{\"a\":{\"b\":{\"c\":{\"d\":[1,2,{\"e\":3.5}]}}}}",
        want: "{\"a\":{\"b\":{\"c\":{\"d\":[1,2,{\"e\":3.5}]}}}}",
        got: "{\"a\":{\"b\":{\"c\":{\"d\":[1,2,{\"e\":3.5}]}}}}",
        conforms: true,
    },
    Case {
        name: "BOUNDARY kk=-4: the Rust's plain-decimal band starts at 1e-5",
        input: "0.00001",
        want: "0.00001",
        got: "0.00001",
        conforms: true,
    },
    Case {
        name: "kk=-4 with a fractional mantissa",
        input: "0.000012",
        want: "0.000012",
        got: "0.000012",
        conforms: true,
    },
    Case {
        name: "kk=-4 at the top of the band, just under 1e-4",
        input: "0.00009999999",
        want: "0.00009999999",
        got: "0.00009999999",
        conforms: true,
    },
    Case {
        name: "kk=-4, negative, in an array with its int neighbour",
        input: "[-0.00001,0]",
        want: "[-0.00001,0]",
        got: "[-0.00001,0]",
        conforms: true,
    },
    Case {
        name: "ONE STEP BELOW the kk=-4 band: all three ports agree (exponent)",
        input: "9.99999e-6",
        want: "9.99999e-6",
        got: "0.00000999999",
        conforms: false,
    },
    Case {
        name: "ONE STEP ABOVE the kk=-4 band: all three ports agree (plain)",
        input: "0.0001",
        want: "0.0001",
        got: "0.0001",
        conforms: true,
    },
    Case {
        name: "kk=6: the last plain-decimal step, all three ports agree",
        input: "999999.0",
        want: "999999.0",
        got: "999999.0",
        conforms: true,
    },
    Case {
        name: "kk=7: the Go port's cutover, the Rust still writes it in full",
        input: "1000000.0",
        want: "1000000.0",
        got: "1000000.0",
        conforms: true,
    },
    Case {
        name: "kk=7 with a fractional part",
        input: "9999999.0",
        want: "9999999.0",
        got: "9999999.0",
        conforms: true,
    },
    Case {
        name: "kk=7 at the bottom of the band",
        input: "1500000.0",
        want: "1500000.0",
        got: "1500000.0",
        conforms: true,
    },
    Case {
        name: "kk=16: the last plain-decimal step before the exponent band",
        input: "1000000000000000.0",
        want: "1000000000000000.0",
        got: "1000000000000000.0",
        conforms: true,
    },
    Case {
        name: "kk=16, the exact 2^53 float beside its (different) int neighbour",
        input: "[9007199254740993,9007199254740992.0]",
        want: "[9007199254740993,9007199254740992.0]",
        got: "[9007199254740993,9007199254740992.0]",
        conforms: true,
    },
    Case {
        name: "ONE STEP ABOVE the kk=16 band: all three ports agree (exponent)",
        input: "1e+17",
        want: "1e+17",
        got: "100000000000000000.0",
        conforms: false,
    },
    Case {
        name: "the whole float band in one value, so ordering is visible",
        input: "[0.00001,0.0001,999999.0,1000000.0,1000000000000000.0,1e+16]",
        want: "[0.00001,0.0001,999999.0,1000000.0,1000000000000000.0,1e+16]",
        got: "[0.00001,0.0001,999999.0,1000000.0,1000000000000000.0,10000000000000000.0]",
        conforms: false,
    },
    Case {
        name: "the signed exponent inside a structure, where a port that forgot it cannot hide",
        input: "[1e+16,1e+17,1e+21]",
        want: "[1e+16,1e+17,1e+21]",
        got: "[10000000000000000.0,100000000000000000.0,1000000000000000000000.0]",
        conforms: false,
    },
    Case {
        name: "the high band at kk = 100",
        input: "1e+100",
        want: "1e+100",
        got: "10000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000.0",
        conforms: false,
    },
    Case {
        name: "the smallest positive subnormal",
        input: "5e-324",
        want: "5e-324",
        got: "0.000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000005",
        conforms: false,
    },
    Case {
        name: "the largest finite f64",
        input: "1.7976931348623157e+308",
        want: "1.7976931348623157e+308",
        got: "179769313486231570000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000.0",
        conforms: false,
    },
    Case {
        name: "ordinary decimals, for the record",
        input: "[0.1,0.3,1.0,1000.0]",
        want: "[0.1,0.3,1.0,1000.0]",
        got: "[0.1,0.3,1.0,1000.0]",
        conforms: true,
    },
    Case {
        name: "an exact tie between two shortest forms takes the even digit",
        input: "[574536394552473.2,-574536394552473.8]",
        want: "[574536394552473.2,-574536394552473.8]",
        got: "[574536394552473.2,-574536394552473.8]",
        conforms: true,
    },
    Case {
        name: "a sealed entry body scored against null: `expected` is written",
        input: "{\"delta\":{\"after\":2.5,\"before\":null,\"changed\":true,\"magnitude\":1.0},\"expected\":null,\"imbalance\":1.0,\"seq\":3,\"ts\":3000}",
        want: "{\"delta\":{\"after\":2.5,\"before\":null,\"changed\":true,\"magnitude\":1.0},\"expected\":null,\"imbalance\":1.0,\"seq\":3,\"ts\":3000}",
        got: "{\"delta\":{\"after\":2.5,\"before\":null,\"changed\":true,\"magnitude\":1.0},\"expected\":null,\"imbalance\":1.0,\"seq\":3,\"ts\":3000}",
        conforms: true,
    },
    Case {
        name: "a sealed entry body with no prior: `expected` is absent",
        input: "{\"delta\":{\"after\":2.5,\"before\":null,\"changed\":true,\"magnitude\":1.0},\"seq\":1,\"ts\":3000}",
        want: "{\"delta\":{\"after\":2.5,\"before\":null,\"changed\":true,\"magnitude\":1.0},\"seq\":1,\"ts\":3000}",
        got: "{\"delta\":{\"after\":2.5,\"before\":null,\"changed\":true,\"magnitude\":1.0},\"seq\":1,\"ts\":3000}",
        conforms: true,
    },
];

#[test]
fn writer_bytes_are_pinned() {
    for c in CASES {
        assert_eq!(&canon(c.input), c.got, "case bytes moved: {}", c.name);
    }
}

#[test]
fn tie_case40_matches_quilt_vector() {
    // jb0-conformance-differential.md §3.1 (upstream case "an exact tie between
    // two shortest forms takes the even digit", commit 971f9f1): Rust std
    // picked the odd tie digit `574536394552473.3`; ryū / CPython repr / this
    // writer take the even `574536394552473.2`.
    let c = &CASES[40];
    assert_eq!(c.want, "[574536394552473.2,-574536394552473.8]");
    assert_eq!(canon(c.input), c.want);
    assert!(c.conforms, "the round-half-even tie digit must match quilt/tape.py");
}

#[test]
fn documented_tally_is_exact() {
    assert_eq!(CASES.len(), 43);
    let hits = CASES.iter().filter(|c| c.conforms).count();
    assert_eq!(hits, 30, "agreements with quilt main canonical-vectors (43 cases)");
}
