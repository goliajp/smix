use super::*;
use crate::{config::Config, state::CaptureSlot};

#[tokio::test]
async fn reuse_revokes_the_original_rollback_token_even_during_startup() {
    let root = tempfile::tempdir().unwrap();
    let state = AppState {
        cfg: Config {
            bind: "127.0.0.1:0".parse().unwrap(),
            stream_root: root.path().display().to_string(),
            store_root: root.path().display().to_string(),
        },
        store: std::sync::Arc::new(smix_store::Store::open(root.path()).unwrap()),
        captures: Default::default(),
    };
    let slot = CaptureSlot::default();
    let token = slot.rollback_token.clone().unwrap();
    state.captures.lock().await.insert("SIM".into(), slot);
    let reply = start_capture(State(state.clone()), Json(StartReq { udid: "SIM".into() }))
        .await
        .unwrap();
    assert_eq!(reply.0["status"], "already_started");
    assert!(reply.0.get("rollbackToken").is_none());

    let reply = rollback_capture(
        State(state.clone()),
        Json(RollbackReq {
            udid: "SIM".into(),
            token,
        }),
    )
    .await
    .unwrap();
    assert_eq!(reply.0["status"], "retained");
    assert!(state.captures.lock().await.contains_key("SIM"));
}
