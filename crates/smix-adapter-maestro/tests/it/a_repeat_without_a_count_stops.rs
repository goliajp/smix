//! A `repeat` with no count stops after its limit when its condition never goes false.

use crate::silent_app::SilentMockApp;
use smix_adapter_maestro::{Adapter, RunError, parse_flow_yaml};
use std::time::Duration;

// The mock answers at once, so a runaway loop never yields to a timer on its
// own runtime: it runs on a thread of its own and is waited for from here.
#[test]
fn a_condition_that_always_holds_ends_in_a_named_failure() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let app = SilentMockApp {
            on_screen: vec![r#"{ id="more" }"#.into()],
            ..Default::default()
        };
        let flow = parse_flow_yaml(
            "appId: com.t\n---\n- repeat:\n    while:\n      visible: { id: more }\n    commands:\n      - tapOn: { id: more }\n",
        )
        .unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let base = tempfile::tempdir().expect("a base directory");
        let ran = runtime.block_on(async {
            Adapter::new(&app, base.path().to_path_buf())
                .run(&flow)
                .await
                .map(|_| ())
        });
        tx.send(ran).unwrap();
    });
    let ran = rx
        .recv_timeout(Duration::from_secs(60))
        .expect("the loop stops on its own within a minute");
    let Err(RunError::Sdk(failure)) = ran else {
        panic!("a named failure, got {ran:?}");
    };
    assert!(
        failure.message.contains("max iterations (1000) exceeded"),
        "{}",
        failure.message
    );
}
