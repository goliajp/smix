//! `waitForAnimationToEnd` on a physical iPhone compares frames the
//! runner on the phone takes, by the same stillness rule a simulator's
//! frames are compared by, and settles once two in a row match.
//!
//! The phone is the real devicectl backend with a made-up identifier; the
//! runner is a stand-in on a local port that serves an animation and then
//! a still screen. Nothing reaches devicectl or a device.

use smix_adapter_maestro::{Adapter, RunStepReport, parse_flow_yaml};
use smix_sdk::devicectl_device::DevicectlClient;
use smix_sdk::{App, HttpRunnerClient, SimctlDriver};

use crate::plain_runner::{Answer, runner};

const PHONE: &str = "00008110-000A1B2C3D4E5F60";

/// A 64x64 grayscale PNG, black left of `edge` and white from it on.
fn frame(edge: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, 64, 64);
        e.set_color(png::ColorType::Grayscale);
        e.set_depth(png::BitDepth::Eight);
        let pixels: Vec<u8> = (0..64 * 64)
            .map(|i| if i % 64 < edge { 0 } else { 255 })
            .collect();
        e.write_header().unwrap().write_image_data(&pixels).unwrap();
    }
    out
}

#[tokio::test]
async fn a_phone_settles_on_frames_its_runner_took() {
    // two moving frames, then a still screen from then on
    let (port, asked) = runner(
        &[
            ("/screenshot", Answer::bytes("200 OK", frame(32))),
            ("/screenshot", Answer::bytes("200 OK", frame(48))),
            ("/screenshot", Answer::bytes("200 OK", frame(0))),
        ],
        Answer::new("404 Not Found", ""),
    );
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let app = App::new_with(
        Box::new(SimctlDriver::new(client)),
        Box::new(DevicectlClient::new(PHONE)),
    )
    .with_udid(PHONE);
    let flow = parse_flow_yaml("appId: com.t\n---\n- waitForAnimationToEnd: 5000\n")
        .expect("the step parses");
    let base = tempfile::tempdir().expect("a base directory");
    let report = Adapter::new(&app, base.path().to_path_buf())
        .run(&flow)
        .await
        .expect("a phone waits for its animation");
    assert!(
        matches!(report.steps[0], RunStepReport::Ok),
        "{:?}",
        report.steps
    );
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let shots = asked
        .methods()
        .iter()
        .filter(|m| *m == "GET /screenshot")
        .count();
    // moving, moving, still, still: the fourth frame matches the third
    assert_eq!(shots, 4, "{:?}", asked.methods());
}
