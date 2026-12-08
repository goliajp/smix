//! An Apple TV has no touch screen: what `smix_swipe` reports for its
//! runner's refusal names the `smix_press_key` call to make instead.

use smix_input::SwipeDirection;
use smix_input::tv_swipe::{SwipeEntry, UNSUPPORTED_ON_PLATFORM, remote_key};
use smix_sdk::{App, HttpRunnerClient, SimctlClient, SimctlDriver};
use std::io::{BufRead, BufReader, Read, Write};

/// A runner that answers every request with `answer`.
fn runner_answering(answer: String) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let port = listener.local_addr().expect("local addr").port();
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(sock) = conn else { return };
            let mut reader = BufReader::new(sock);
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
            let _ = write!(
                reader.get_mut(),
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    port
}

fn app_on(port: u16) -> App {
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    App::new(SimctlDriver::new(client), SimctlClient::new())
}

#[tokio::test]
async fn an_apple_tv_s_refusal_names_the_tool_to_call() {
    let television = serde_json::json!({
        "ok": false, "error": UNSUPPORTED_ON_PLATFORM, "saw": "an Apple TV has no touch screen"
    })
    .to_string();
    let app = app_on(runner_answering(television));
    let mut checked = 0;
    for direction in SwipeDirection::ALL {
        let (from, to) = smix_mcp::swipe_path(Some(direction.as_str()), None, None)
            .expect("a direction is a swipe");
        let failure = app
            .swipe_at_coord(from, to)
            .await
            .expect_err("a television takes no swipe");
        let said = smix_mcp::swipe_refused(failure, from, to);
        assert!(said.contains("Apple TV") && said.contains("tvOS"), "{said}");
        let wanted = SwipeEntry::Mcp.press_key(remote_key(direction));
        assert!(
            said.contains(&wanted),
            "swipe {direction} wants `{wanted}`: {said}"
        );
        checked += 1;
    }
    assert_eq!(checked, 4);
    assert_eq!(
        SwipeEntry::Mcp.press_key(remote_key(SwipeDirection::Up)),
        r#"smix_press_key { "key": "arrowDown" }"#
    );
}

#[tokio::test]
async fn a_swipe_a_touch_screen_took_is_not_refused() {
    let app = app_on(runner_answering(r#"{"ok":true}"#.to_string()));
    let (from, to) = SwipeDirection::Up.finger_path();
    app.swipe_at_coord(from, to)
        .await
        .expect("the swipe is sent");
}
