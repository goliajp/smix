//! A run that stops at the foreground step still ends the session it opened.
//!
//! The animations step says that what it quietened is put back "on every
//! path out of here from this point on", and the session-close cascade
//! below it exists so a runner-side session does not linger until its
//! idle sweep. A foreground failure returned straight out of the run,
//! past both. The animations half needs a device to observe; the session
//! half is on the wire, so that is what this pins.

use smix_adapter_maestro::run_flow_code;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_foreground_still_closes_the_session() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/session/open"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "ok": true,
            "sessionId": "sess-fg-1",
            "activatedOnce": false,
            "serverTimeMs": 0
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/foreground"))
        .respond_with(ResponseTemplate::new(500))
        .expect(1..)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/session/close"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "ok": true })))
        .expect(1)
        .named("the session the run opened is closed")
        .mount(&server)
        .await;

    let dir = std::env::temp_dir().join(format!("smix-fg-close-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let flow = dir.join("flow.yaml");
    std::fs::write(
        &flow,
        "appId: com.smix.fgfail\n---\n- assertTrue: ${1 == 1}\n",
    )
    .unwrap();

    let code = run_flow_code(super::bundle_from_yaml::args_for(
        flow,
        server.address().port(),
        None,
    ))
    .await;
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(code, 3, "a foreground failure exits 3");
    server.verify().await;
}
