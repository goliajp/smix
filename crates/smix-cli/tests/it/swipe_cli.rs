//! `smix swipe` exists, and takes the same four directions the MCP tool does.
//!
//! `smix_swipe` has been in the MCP server for as long as the server has
//! existed. The CLI never grew a counterpart, so the one capability a
//! plugin is not allowed to have — something smix cannot do on its own —
//! was sitting in the tool list. The v2.13 cold plan wrote that rule
//! down; the parity gate only ever checked the other direction, that a
//! skill does not name a command the CLI lacks.
//!
//! Direction words are asserted here rather than trusted to the parser,
//! because "which way does `up` mean" is a decision every swipe entry has
//! to share: it names the way the finger moves, as a flow's
//! `swipe: { direction }` does. A CLI that inverted it would be a working
//! command that did the opposite thing.

use std::process::Command;

fn smix() -> Command {
    Command::new(env!("CARGO_BIN_EXE_smix"))
}

#[test]
fn swipe_is_a_subcommand() {
    let out = smix().args(["swipe", "--help"]).output().expect("run smix");
    assert!(
        out.status.success(),
        "`smix swipe --help` failed — MCP has smix_swipe and the CLI must \
         too.\nstderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn swipe_help_names_all_four_directions() {
    let out = smix().args(["swipe", "--help"]).output().expect("run smix");
    let help = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    for dir in ["up", "down", "left", "right"] {
        assert!(
            help.contains(dir),
            "`smix swipe --help` does not mention `{dir}`. The MCP tool takes \
             all four; a CLI that takes fewer is a narrower capability wearing \
             the same name.\n{help}"
        );
    }
}

/// The direction is the way the finger moves, and the help has to say so:
/// `scroll` takes the same four words with the other meaning.
#[test]
fn swipe_help_says_the_direction_is_the_way_the_finger_moves() {
    let out = smix().args(["swipe", "--help"]).output().expect("run smix");
    let help = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        help.contains("finger"),
        "`smix swipe --help` does not say that the direction names the way \
         the finger moves.\n{help}"
    );
    assert!(
        !help.contains("want to see"),
        "`smix swipe --help` still describes the direction as what you want \
         to see; that is what `scroll` means by it.\n{help}"
    );
}

/// An unknown direction is refused, and the refusal is about the
/// direction.
///
/// Asserting only on a non-zero exit passed before `swipe` existed at
/// all — every argument fails when the subcommand does not parse. A test
/// that is green before its feature is written is measuring the wrong
/// thing, so this reads what the refusal says.
#[test]
fn an_unknown_direction_is_refused_as_a_direction() {
    let machine = tempfile::tempdir().expect("isolated device ledger");
    let out = smix()
        .env("SMIX_MACHINE_DIR", machine.path())
        .args(["swipe", "--direction", "sideways"])
        .output()
        .expect("run smix");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !out.status.success(),
        "`smix swipe --direction sideways` succeeded. A direction the driver cannot \
         express has to fail loudly, not pick something."
    );
    assert!(
        said.contains("sideways") || said.contains("direction"),
        "`smix swipe --direction sideways` failed without saying the direction was the \
         problem. The reader has to learn which word was wrong.\n{said}"
    );
}

type Asked = std::sync::Arc<std::sync::Mutex<Vec<(String, serde_json::Value)>>>;

/// A runner that answers every request with `{"ok":true}` and keeps what
/// it was asked: (route, body) per POST, in order.
fn recording_runner() -> (u16, Asked) {
    runner_answering(r#"{"ok":true}"#.to_string())
}

/// The same, answering every request with `answer`.
fn runner_answering(answer: String) -> (u16, Asked) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let port = listener.local_addr().expect("local addr").port();
    let seen = Asked::default();
    let sink = std::sync::Arc::clone(&seen);
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(sock) = conn else { return };
            let mut reader = BufReader::new(sock);
            let mut request_line = String::new();
            if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
                continue;
            }
            let mut length = 0usize;
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                    break;
                }
                if let Some((name, value)) = header.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse().expect("a numeric content-length");
                }
            }
            let mut body = vec![0u8; length];
            reader.read_exact(&mut body).expect("the announced body");
            let mut words = request_line.split_whitespace();
            if words.next() == Some("POST") {
                let route = words.next().unwrap_or("").to_string();
                let body = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
                sink.lock().expect("recorder").push((route, body));
            }
            let _ = write!(
                reader.get_mut(),
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    (port, seen)
}

/// `--direction` is the way the finger travels, on both platforms, and the
/// gesture is the one the core function gives — the same one a flow's
/// `swipe: { direction }` sends. The runner's own direction route is what
/// scrolling uses, where the word means the opposite; a swipe that went
/// there would move the other way.
#[test]
fn a_direction_is_sent_as_the_fingers_path_on_both_platforms() {
    use smix_input::SwipeDirection;
    let mut checked = 0;
    for platform in ["ios", "android"] {
        for direction in SwipeDirection::ALL {
            let (port, seen) = recording_runner();
            let machine = tempfile::tempdir().expect("isolated device ledger");
            let out = smix()
                .env("SMIX_MACHINE_DIR", machine.path())
                .env_remove("SMIX_RUNNER_PORT")
                .args([
                    "swipe",
                    "--direction",
                    direction.as_str(),
                    "--runner-port",
                    &port.to_string(),
                    "--platform",
                    platform,
                ])
                .output()
                .expect("run smix");
            assert!(
                out.status.success(),
                "`smix swipe --direction {direction} --platform {platform}` failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let (from, to) = direction.finger_path();
            let asked = seen.lock().expect("recorder").clone();
            assert_eq!(
                asked,
                vec![(
                    "/swipe-at-norm-coord".to_string(),
                    serde_json::json!({
                        "fromNx": from.0, "fromNy": from.1, "toNx": to.0, "toNy": to.1
                    })
                )],
                "`smix swipe --direction {direction}` on {platform} must be one coordinate \
                 swipe along the finger's path"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 8, "four directions on two platforms");
}

/// An Apple TV has no touch screen. Its runner refuses a swipe by name, and
/// the command line names the `smix press-key` to run instead, for a
/// direction and for a pair of points alike.
#[test]
fn an_apple_tv_refuses_a_swipe_and_names_the_key_press() {
    use smix_input::SwipeDirection;
    use smix_input::tv_swipe::{SwipeEntry, UNSUPPORTED_ON_PLATFORM, remote_key};
    let television = serde_json::json!({
        "ok": false, "error": UNSUPPORTED_ON_PLATFORM, "saw": "an Apple TV has no touch screen"
    })
    .to_string();
    let mut checked = 0;
    for direction in SwipeDirection::ALL {
        let (from, to) = direction.finger_path();
        let points = [
            format!("{},{}", from.0, from.1),
            format!("{},{}", to.0, to.1),
        ];
        for how in [
            vec!["--direction", direction.as_str()],
            vec!["--from", &points[0], "--to", &points[1]],
        ] {
            let (port, seen) = runner_answering(television.clone());
            let machine = tempfile::tempdir().expect("isolated device ledger");
            let out = smix()
                .env("SMIX_MACHINE_DIR", machine.path())
                .env_remove("SMIX_RUNNER_PORT")
                .arg("swipe")
                .args(&how)
                .args(["--runner-port", &port.to_string(), "--platform", "ios"])
                .output()
                .expect("run smix");
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(
                !out.status.success(),
                "`smix swipe {how:?}` passed on a television"
            );
            assert!(
                said.contains("Apple TV") && said.contains("tvOS"),
                "`smix swipe {how:?}`: {said}"
            );
            let wanted = SwipeEntry::CommandLine.press_key(remote_key(direction));
            assert!(
                said.contains(&wanted),
                "`smix swipe {how:?}` wants `{wanted}`: {said}"
            );
            assert_eq!(
                seen.lock().expect("recorder").len(),
                1,
                "one request, no second try"
            );
            checked += 1;
        }
    }
    assert_eq!(
        checked, 8,
        "four directions, each as a word and as two points"
    );
    assert_eq!(
        SwipeEntry::CommandLine.press_key(remote_key(SwipeDirection::Up)),
        "smix press-key arrowDown"
    );
}
