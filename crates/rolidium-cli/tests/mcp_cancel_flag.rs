//! The cancel flag of the kernel is global: this test has a file (a process) of its own so that it cannot cancel the work of other tests.

use rolidium_cli::mcp::Server;
use serde_json::json;
use std::time::Duration;

#[test]
fn a_cancel_flag_left_by_the_window_does_not_end_a_picture_with_cancelled() {
    let d = std::env::temp_dir().join(format!("rolidium-mcp-cf-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    let mut s = Server::new(Some(&d), Duration::from_secs(60)).unwrap();
    let o = s
        .call_tool("add_cylinder", &json!({"radius": 30, "height": 80}))
        .unwrap();
    assert!(!o.is_error, "{}", o.text);
    // the window stops its own finer mesh with the global flag of the kernel and a step of the agent that follows meets the flag
    rolidium_kernel::request_cancel();
    let o = s
        .call_tool(
            "render_view",
            &json!({"view": "iso", "width": 200, "height": 150}),
        )
        .unwrap();
    rolidium_kernel::reset_cancel();
    assert!(!o.is_error, "{}", o.text);
    assert!(o.image.is_some());
}
