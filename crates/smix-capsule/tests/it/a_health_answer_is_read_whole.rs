//! `health_detail` tells an answer that ended early from one that does not
//! say: only the second is a runner older than the question.

use smix_capsule::runner::{HealthDetail, SOFT_CYCLE_GRACE, health_detail};
use std::io::{Read, Write};
use std::net::TcpListener;

const DETAIL: &str = r#"{"ok":true,"startedAtMs":1765500000000}"#;

/// What `health_detail` makes of a server that sends `response` and closes.
fn read(response: String) -> HealthDetail {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind a free port");
    let port = listener.local_addr().expect("its address").port();
    let served = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("one connection");
        let mut request = [0u8; 512];
        let _ = stream.read(&mut request).expect("the request");
        stream.write_all(response.as_bytes()).expect("the answer");
    });
    let detail = health_detail(port);
    served.join().expect("the server thread");
    detail
}

#[test]
fn an_answer_that_ended_before_its_length_is_cut_short() {
    let head = format!(
        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n",
        DETAIL.len()
    );
    for sent in [
        "HTTP/1.1 200 OK\r\ncontent-".to_string(),
        head.clone(),
        format!("{head}{}", &DETAIL[..DETAIL.len() - 1]),
    ] {
        let detail = read(sent.clone());
        assert!(
            matches!(detail, HealthDetail::CutShort),
            "{sent:?}: {detail:?}"
        );
    }
    let whole = read(format!("{head}{DETAIL}"));
    let HealthDetail::Said(health) = whole else {
        panic!("{whole:?}");
    };
    assert_eq!(health.started_at_ms, Some(1_765_500_000_000));
}

#[test]
fn a_whole_answer_of_an_older_runner_says_no_start() {
    for response in [
        "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n",
        "HTTP/1.1 200 OK\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\n{\"ok\":true}",
    ] {
        let detail = read(response.to_string());
        let HealthDetail::Said(health) = detail else {
            panic!("{response:?}: {detail:?}");
        };
        assert!(health.ok);
        assert_eq!(health.started_at_ms, None, "{response:?}");
    }
    let refused = read("HTTP/1.1 500 Internal Server Error\r\n\r\n".to_string());
    assert!(matches!(refused, HealthDetail::NoAnswer), "{refused:?}");
}

/// The host looks for a runner restarting in place past the grace the
/// runner itself waits, so the two lengths are one.
#[test]
fn the_grace_the_host_waits_out_is_the_one_the_runner_takes() {
    const SWIFT: &str =
        include_str!("../../../../swift-bridge/Sources/SmixRunnerCore/SmixRunnerServer.swift");
    let defaults: Vec<f64> = SWIFT
        .lines()
        .filter_map(|line| line.split_once("restartGraceSeconds: TimeInterval = "))
        .map(|(_, seconds)| seconds.trim().parse().expect("a number of seconds"))
        .collect();
    assert_eq!(defaults, [SOFT_CYCLE_GRACE.as_secs_f64()]);
    let (_, call) = SWIFT
        .split_once("try await Self.runServerLoop(")
        .expect("the runner runs its loop");
    let (arguments, _) = call.split_once(')').expect("the end of the call");
    assert!(
        !arguments.contains("restartGraceSeconds"),
        "the runner no longer takes the default: {arguments}"
    );
}
