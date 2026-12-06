// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The units of the loads of the analysis (D142): a force in kN or MN and a pressure in Pa or kPa give the same result as the same load in newtons and MPa; the verdict lines are in the text.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::Duration;

fn call(s: &mut Server, tool: &str, args: Value) -> (bool, String) {
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let ans: Value = serde_json::from_str(&s.handle(&req.to_string()).unwrap()).unwrap();
    let r = &ans["result"];
    (
        r["isError"].as_bool().unwrap_or(false),
        r["content"][0]["text"].as_str().unwrap_or("").to_string(),
    )
}

fn number_after(text: &str, key: &str) -> f64 {
    let i = text.find(key).unwrap_or_else(|| panic!("no '{key}' in {text}")) + key.len();
    text[i..]
        .trim_start()
        .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

fn beam() -> Server {
    let d = std::env::temp_dir().join(format!("rolidium-units-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    let mut s = Server::new(Some(&d), Duration::from_secs(300)).unwrap();
    let (e, t) = call(&mut s, "add_box", json!({"x": 100, "y": 10, "z": 10}));
    assert!(!e, "{t}");
    s
}

#[test]
fn twelve_kilonewtons_are_twelve_thousand_newtons_and_a_pressure_in_kpa_is_the_same_in_mpa() {
    let mut s = beam();
    let base = json!({"material": "steel S235", "fix": "-x@0", "size": 3.0, "quick": true, "image": false});
    let run = |s: &mut Server, extra: Value| {
        let mut a = base.clone();
        for (k, v) in extra.as_object().unwrap() {
            a[k] = v.clone();
        }
        let (e, t) = call(s, "analyze", a);
        assert!(!e, "{t}");
        t
    };
    let n = run(&mut s, json!({"force": "+x@100 0 0 -12000"}));
    let kn = run(&mut s, json!({"force": "+x@100 0 0 -12", "force_unit": "kN"}));
    for key in ["Largest movement:", "Largest von Mises stress:"] {
        assert_eq!(number_after(&n, key), number_after(&kn, key), "{key}");
    }
    let mn = run(&mut s, json!({"force": "+x@100 0 0 -0.012", "force_unit": "MN"}));
    assert_eq!(
        number_after(&n, "Largest movement:"),
        number_after(&mn, "Largest movement:")
    );
    // a pressure of 3 MPa on the top is 3000 kPa and 3000000 Pa
    let p = run(&mut s, json!({"pressure": "+z@10 3"}));
    let kpa = run(&mut s, json!({"pressure": "+z@10 3000", "pressure_unit": "kPa"}));
    let pa = run(
        &mut s,
        json!({"pressure": "+z@10 3000000", "pressure_unit": "Pa"}),
    );
    for t in [&kpa, &pa] {
        assert_eq!(
            number_after(&p, "Largest movement:"),
            number_after(t, "Largest movement:")
        );
    }
    // an unknown unit is refused with the units that there are
    let (e, t) = call(
        &mut s,
        "analyze",
        json!({"material": "steel S235", "fix": "-x@0", "force": "+x@100 0 0 -1", "force_unit": "lbf"}),
    );
    assert!(e && t.contains("N, kN or MN"), "{t}");
    // the verdict: the warning, the accuracy and the state of the part come first
    assert!(n.starts_with("Experimental feature."), "{n}");
    assert!(n.contains("Accuracy of the calculation: not checked"), "{n}");
    assert!(n.contains("Yield at "), "{n}");
}
