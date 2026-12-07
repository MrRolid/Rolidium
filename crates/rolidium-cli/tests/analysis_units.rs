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
    // the summary comes first: the verdict on the part, then the rows in their order, and the warning once
    // (12 kN across the end of this bar is far more than it bears: the verdict says so first)
    assert!(
        n.starts_with("RESULT: The part probably breaks. Ultimate strength exceeded"),
        "{n}"
    );
    assert_eq!(n.matches("Experimental feature.").count(), 1, "{n}");
    assert!(n.find("Safety against yield: ").unwrap() < n.find("Largest stress that is believed: ").unwrap());
    assert!(n.find("Accuracy of the calculation: ").unwrap() < n.find("Yield at ").unwrap());
    assert!(n.find("Yield at ").unwrap() < n.find("DETAILS").unwrap());
    assert!(n.contains("Accuracy of the calculation: not checked"), "{n}");
    assert!(n.contains("Yield at "), "{n}");
}

#[test]
fn the_verdict_says_what_happens_to_the_part_apart_from_how_accurate_the_calculation_is() {
    let mut s = beam();
    let run = |s: &mut Server, force: &str| {
        let (e, t) = call(
            s,
            "analyze",
            json!({"material": "steel S235", "fix": "-x@0", "force": force, "size": 3.0, "quick": true, "image": false}),
        );
        assert!(!e, "{t}");
        t
    };
    // a light load: elastic, and the multiples of the load are told with the force at which the part yields and breaks
    let light = run(&mut s, "+x@100 0 0 -50");
    assert!(
        light.contains("Elastic range: the part returns to its original shape after the load is taken off"),
        "{light}"
    );
    assert!(
        light.contains("Yield at ")
            && light.contains(" times the load given (")
            && light.contains("break at "),
        "{light}"
    );
    assert!(
        !light.contains("Above the yield strength the calculation is linear"),
        "{light}"
    );
    // the accuracy and the state of the part are two lines, the first is not "the part broke"
    assert!(
        light.contains("Accuracy of the calculation: not checked"),
        "{light}"
    );
    // a load over the yield strength (S235: 235 MPa) but not over the ultimate one (360 MPa): 1 kN across the end of 100 mm gives about 600 MPa at the root of the beam, so use 450 N for about 270 MPa
    let bent = run(&mut s, "+x@100 0 0 -450");
    assert!(
        bent.contains("Yield strength exceeded: the part is permanently deformed"),
        "{bent}"
    );
    assert!(
        bent.contains("Above the yield strength the calculation is linear"),
        "{bent}"
    );
    let broken = run(&mut s, "+x@100 0 0 -3000");
    assert!(
        broken.contains("Ultimate strength exceeded: the part probably breaks"),
        "{broken}"
    );
    // the force at which the part yields: about 235 / 270 of 450 N, read back from the line (in N or kN)
    let line = bent.lines().find(|l| l.starts_with("Yield at ")).unwrap();
    assert!(line.contains(" N)") || line.contains(" kN)"), "{line}");
    // the material with its values
    assert!(
        light.contains("yield strength 235 MPa") && light.contains("ultimate strength"),
        "{light}"
    );
}
