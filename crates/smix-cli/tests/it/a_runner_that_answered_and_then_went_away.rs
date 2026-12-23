//! A runner that answered `/health` and is then gone is the host's
//! failure, however it went: the connection refused with `/health` gone
//! too, or the connection reset or closed with the request unanswered.
//! Each exits 6, as a port nothing ever answered on does, wherever in the
//! run the runner went: before the session opened or in a step. The
//! sentence never says nothing answered.
//!
//! The refused case once read a reset instead: its fake dropped the
//! listener and gave the port back, so a fake runner of a test running
//! beside it could be given the port and reset the connection. Each case
//! is driven on purpose here, and the port stays held by the test until
//! the test is done, on Linux and on a Mac alike.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::exit_6_is_read_from_the_error_s_type::{HEALTH, asked_for, run_on};
use super::nobody_listens::{NobodyListens, nobody_listens};
use super::plain_runner::stand_in::{Connection, beside, serving_on};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::process::Output;
use std::time::Duration;

/// Answers `/health` on `stream` and closes its side only after the
/// client closed its own, so the close is never a reset.
fn answer_health(mut stream: Connection) {
    stream.write_all(HEALTH.as_bytes()).expect("the answer");
    stream
        .shutdown(Shutdown::Write)
        .expect("closing the answer");
    let _ = stream.read_to_end(&mut Vec::new());
}

/// Resets `stream`: with a linger of zero the close sends RST, not FIN.
fn reset(stream: Connection) {
    let linger = libc::linger {
        l_onoff: 1,
        l_linger: 0,
    };
    // SAFETY: the option is one `linger`, read for exactly its size from a
    // value that outlives the call
    let set = unsafe {
        libc::setsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_LINGER,
            std::ptr::addr_of!(linger).cast::<libc::c_void>(),
            std::mem::size_of::<libc::linger>() as libc::socklen_t,
        )
    };
    assert_eq!(set, 0, "SO_LINGER: {}", std::io::Error::last_os_error());
    drop(stream);
}

/// A runner that answers `/health` once and stops listening before the
/// answer is written, so every later connection is refused. The port is
/// held until the value is dropped.
fn answers_health_once_and_stops_listening() -> NobodyListens {
    let port = nobody_listens();
    serving_on(port.listener(), |mut incoming| {
        let Some(stream) = incoming.next() else {
            return;
        };
        assert_eq!(asked_for(&stream), "/health");
        incoming.stop_listening();
        answer_health(stream);
    });
    port
}

/// A runner that answers every `/health` and resets the connection of
/// every other request once it has read it.
fn answers_health_and_resets_the_rest() -> NobodyListens {
    let port = nobody_listens();
    serving_on(port.listener(), |incoming| {
        // at once: an answered connection is held until the client closes it
        incoming.each_at_once(|stream| {
            if asked_for(&stream) == "/health" {
                answer_health(stream);
            } else {
                reset(stream);
            }
        });
    });
    port
}

/// A runner that answers `/health` on its first connection and resets
/// every later one once it has read it, `/health` too: a client of the run
/// that never read `/health` itself meets only resets.
fn answers_health_once_and_resets_the_rest() -> NobodyListens {
    let port = nobody_listens();
    serving_on(port.listener(), |mut incoming| {
        let Some(first) = incoming.next() else {
            return;
        };
        assert_eq!(asked_for(&first), "/health");
        std::thread::scope(|threads| {
            threads.spawn(|| answer_health(first));
            for stream in incoming {
                let _ = asked_for(&stream);
                reset(stream);
            }
        });
    });
    port
}

/// A runner that answers every `/health` and closes the connection of
/// every other request once it has read it, with no answer.
fn answers_health_and_hangs_up_on_the_rest() -> NobodyListens {
    let port = nobody_listens();
    serving_on(port.listener(), |incoming| {
        incoming.each_at_once(|stream| {
            if asked_for(&stream) == "/health" {
                answer_health(stream);
            }
        });
    });
    port
}

/// What `smix run` said, judged the same way for each: exit `code`, the
/// host's, and not the sentence of a port nothing answered on.
fn is_the_host_s(out: &Output, what: &str, code: i32) -> Value {
    let said = object(out, what);
    assert_eq!(
        out.status.code(),
        Some(code),
        "a runner answered on this port: {}",
        text(out)
    );
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    let error = said["error"].as_str().expect("a sentence");
    assert!(
        !error.contains(smix_runner_client::NEVER_ANSWERED),
        "{said}"
    );
    said
}

#[test]
fn a_runner_that_answered_health_and_then_refuses_the_connection_is_exit_6_and_the_host_s() {
    let host = Host::new("health-then-refused");
    let port = answers_health_once_and_stops_listening();
    let out = run_on(&host, &port);
    let said = is_the_host_s(&out, "smix run on a runner that left after /health", 6);
    let error = said["error"].as_str().expect("a sentence");
    assert!(error.contains("runner died mid-session"), "{said}");
}

/// A process another test starts holds a copy of every descriptor from its
/// fork to its exec, close-on-exec or not. The copy here is let go late on
/// purpose.
#[test]
fn a_listener_a_starting_process_still_holds_has_not_stopped() {
    let port = nobody_listens();
    let listener = port.listener();
    let copy = listener.try_clone().expect("a copy");
    let (stopped, has_stopped) = std::sync::mpsc::channel();
    serving_on(listener, move |incoming| {
        incoming.stop_listening();
        let _ = stopped.send(());
    });
    beside(move |ending| {
        ending.comes_within(Duration::from_millis(300));
        drop(copy);
    });
    has_stopped.recv().expect("the stand-in stops");
    let refused = std::net::TcpStream::connect(("127.0.0.1", port.port()))
        .expect_err("the listener was said to have stopped");
    assert_eq!(refused.kind(), std::io::ErrorKind::ConnectionRefused);
}

/// Writes `body` as a JSON answer on `stream`, closing after it.
fn answer(mut stream: Connection, body: &str) {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\
         Content-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).expect("the head");
    stream.write_all(body.as_bytes()).expect("the body");
    stream
        .shutdown(Shutdown::Write)
        .expect("closing the answer");
    let _ = stream.read_to_end(&mut Vec::new());
}

/// A runner that opens a session and brings the app to the front, and
/// stops listening before that last answer is written, so every request of
/// the flow's steps is refused and `/health` with them.
fn opens_a_session_and_stops_listening() -> NobodyListens {
    let port = nobody_listens();
    serving_on(port.listener(), |mut incoming| {
        while let Some(stream) = incoming.next() {
            match asked_for(&stream).as_str() {
                "/health" => answer_health(stream),
                "/session/open" => answer(stream, r#"{"sessionId":"S1","activatedOnce":true}"#),
                "/foreground" => {
                    incoming.stop_listening();
                    answer(stream, r#"{"ok":true}"#);
                    return;
                }
                _ => answer(stream, r#"{"ok":true}"#),
            }
        }
    });
    port
}

#[test]
fn a_runner_that_died_in_a_flow_s_step_is_exit_6_and_the_host_s() {
    let host = Host::new("died-in-a-step");
    let port = opens_a_session_and_stops_listening();
    let out = run_on(&host, &port);
    let said = object(
        &out,
        "smix run on a runner that died after the session opened",
    );
    assert_eq!(out.status.code(), Some(6), "{said}");
    assert_eq!(said["ok"], false, "{said}");
    // the session opened and the app came to the front: the run stopped in
    // its step, not before it
    assert_eq!(said["failure"]["stepIndex"], 1, "{said}");
    assert_eq!(said["failure"]["cause"], "host", "{said}");
    let message = said["failure"]["message"].as_str().expect("a sentence");
    assert!(message.contains("runner died mid-session"), "{said}");
    assert!(
        !message.contains(smix_runner_client::NEVER_ANSWERED),
        "{said}"
    );
}

#[test]
fn a_runner_that_answered_health_and_then_resets_the_connection_is_exit_6_and_the_host_s() {
    let host = Host::new("health-then-reset");
    let port = answers_health_and_resets_the_rest();
    let out = run_on(&host, &port);
    let said = is_the_host_s(&out, "smix run on a runner that resets after /health", 6);
    let error = said["error"].as_str().expect("a sentence");
    // the request went out before the reset: the sentence says it may have
    // acted and never that nothing reached the device
    assert!(error.contains("It may have acted on the device"), "{said}");
    assert!(!error.contains("nothing was sent"), "{said}");
    assert!(!error.contains("not sent:"), "{said}");
}

#[test]
fn a_runner_that_answered_health_and_then_hangs_up_is_exit_6_and_the_host_s() {
    let host = Host::new("health-then-hangs-up");
    let port = answers_health_and_hangs_up_on_the_rest();
    let out = run_on(&host, &port);
    let said = is_the_host_s(&out, "smix run on a runner that hangs up after /health", 6);
    let error = said["error"].as_str().expect("a sentence");
    assert!(
        error.contains("the request was sent and no answer came back"),
        "{said}"
    );
}

#[test]
fn a_runner_that_answered_health_once_and_then_resets_even_health_is_exit_6_and_the_host_s() {
    let host = Host::new("health-once-then-reset");
    let port = answers_health_once_and_resets_the_rest();
    let out = run_on(&host, &port);
    let said = is_the_host_s(
        &out,
        "smix run on a runner that resets every connection after its first",
        6,
    );
    let error = said["error"].as_str().expect("a sentence");
    // the runner went away mid-request: it is not said to be one too old
    // to open a session, and not one that never answered
    assert!(error.contains("It may have acted on the device"), "{said}");
    assert!(!error.contains("runner install --force"), "{said}");
    assert!(
        !error.contains(smix_runner_client::NEVER_ANSWERED),
        "{said}"
    );
}
