// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A plate bent at its support: 100 x 40 x 2 mm of steel S235, one short side held, 100 N down on the opposite side. By hand the bending stress at the support is
//! M / W = 100 N x 100 mm / (40 x 2² / 6 mm³) = 375 MPa, the safety 235 / 375 = 0.63. The stress that is believed is read next to the place that is left out (the end of the support), where the
//! stress rises towards it, and is too low (0.5.0-rc.2: 276 MPa, safety 0.85). Until it is read better, the summary tells both safeties (without the places left out and with them) and the verdict
//! and its colour follow the lower one: in the answer of `analyze` (the summary and the details), in the report and in the answer of the picture of the result.

use rolidium_cli::mcp::Server;
use serde_json::json;
use std::time::Duration;

#[test]
fn the_bent_plate_tells_both_safeties_and_the_verdict_follows_the_lower_one() {
    let dir = std::env::temp_dir().join(format!("rolidium-two-safeties-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Server::new(Some(&dir), Duration::from_secs(1200)).unwrap();
    let r = s
        .call_tool("add_box", &json!({"x": 100.0, "y": 40.0, "z": 2.0}))
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    let r = s
        .call_tool(
            "analyze",
            &json!({"body": 1, "material": "steel S235", "fix": "-x", "force": "+x 0 0 -100", "image": false, "report": "plate.md"}),
        )
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    let text = r.text;
    println!("{text}");
    let a = rolidium_cli::analyze::last_analysis().expect("the result");
    let (without, with) = rolidium_cli::verdict::both_safeties(&a).unwrap_or_else(|| {
        panic!(
            "the stress rises towards the end of the support: both safeties (zone edge {}, singular peak {}, {} / {})",
            a.believed_at_zone_edge, a.peak_is_singular, a.safety, a.safety_with_singular
        )
    });
    let hand = 235.0 / 375.0;
    println!("safety without the places left out {without:.3}, with them {with:.3}, by hand {hand:.3}");
    assert!(with < without);
    // the lower one is near the hand result (the believed one is far off it)
    assert!(
        (with - hand).abs() < 0.12 * hand,
        "the safety with the places left out {with:.3} against {hand:.3} by hand"
    );
    // the summary: the row of the safety has both, the verdict is that of the lower one (the stress with the place, about 365 MPa, is over the ultimate strength 360 MPa: the part
    // probably breaks; with the stress that is believed it would only yield)
    let row = text
        .lines()
        .find(|l| l.starts_with("Safety against yield:"))
        .unwrap();
    assert!(
        row.contains(&format!("{without:.2} without the places that are left out"))
            && row.contains(&format!("{with:.2} with them")),
        "{row}"
    );
    let head = text.lines().next().unwrap();
    let expect = if a.max_von_mises > 360.0 {
        rolidium_cli::summary::HEAD_BREAK
    } else {
        rolidium_cli::summary::HEAD_YIELD
    };
    assert!(
        head.contains(expect),
        "the verdict follows the lower safety: {head}"
    );
    // the load at yield follows the lower safety too
    assert!(
        text.contains(&format!(
            "{} times the load given",
            rolidium_cli::verdict::times_text(with)
        )),
        "{text}"
    );
    // the details
    assert!(
        text.contains(&format!("Safety with the places that are left out {with:.2}")),
        "{text}"
    );
    // the report says the same
    let md = std::fs::read_to_string(dir.join("plate.md")).unwrap();
    assert!(
        md.contains(&format!("{with:.2} with them")) && md.contains(expect),
        "{md}"
    );
    // the answer with the picture of the result
    let r = s
        .call_tool(
            "render_view",
            &json!({"result": true, "width": 200, "height": 150}),
        )
        .unwrap();
    assert!(
        r.text
            .contains(&format!("{with:.2} with the places that are left out")),
        "{}",
        r.text
    );
    let _ = std::fs::remove_dir_all(&dir);
}
