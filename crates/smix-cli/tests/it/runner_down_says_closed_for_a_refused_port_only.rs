//! `smix runner down` says a port is closed only when a connection to it
//! is refused.
//!
//! It asked whether `/health` answered and said `port N closed` when it
//! did not, so a listener that takes the connection and says nothing was
//! reported closed while it still held the port. The listener here is the
//! test's own, on a port of its own, and no ledger names a device.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{smix, text};
use super::host_state_is_read_back::a_workspace;

#[test]
fn a_port_that_takes_the_connection_and_says_nothing_is_not_reported_closed() {
    let (m, _) = a_workspace("down-silent-port");
    // nothing is read or written: the connection waits in the backlog
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();

    let port_text = port.to_string();
    let mut c = smix(
        &m,
        &["runner", "down", "--runner-port", &port_text, "--json"],
    );
    c.env("HOME", &*m)
        .env_remove("SMIX_RUNNER_PORT")
        .current_dir(&*m);
    let out = c.output().expect("smix runs");
    drop(listener);
    let said = text(&out);

    assert!(
        !said.contains(&format!("port {port} closed")),
        "a port that was never refused was called closed:\n{said}"
    );
    assert!(
        said.contains(&format!("port {port} was not refused after teardown: ")),
        "the failure does not say the port was not refused:\n{said}"
    );
    assert_eq!(out.status.code(), Some(1), "{said}");
    let result = object(&out, "smix runner down --json");
    assert_eq!(result["verb"], "runner down", "{result}");
    assert_eq!(result["ok"], false, "{result}");
    assert_eq!(result["verified"], false, "{result}");
    assert!(
        result["why"]
            .as_str()
            .is_some_and(|why| why.contains("was not refused after teardown")),
        "{result}"
    );
    assert_eq!(result["after"]["port"], port, "{result}");
    assert!(result["after"]["answers"].is_null(), "{result}");
}
