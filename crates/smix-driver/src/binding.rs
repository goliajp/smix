//! Driver operations shared by the Node and UniFFI language bindings.
use crate::{ScreenAtTouch, point_tap, settle::Settle, transport_to_failure};
use smix_input::{KeyName, SwipeDirection};
pub use smix_runner_client::RunnerTransportError;
use smix_runner_client::{HttpRunnerClient, PerceivedTree};
use smix_runner_wire::{
    SessionAppLifecycleRequest, SessionCloseRequest, SessionListResponse, SessionOpenRequest,
    SessionRelaunchAppRequest, SessionRenewActivationRequest, SystemPopup, TapAtCoordResult,
};
use smix_selector_resolver::failure::ExpectationFailure;

/// A runner connection for the operations exposed by the language SDKs.
pub struct BindingDriver {
    runner: HttpRunnerClient,
}

impl BindingDriver {
    /// Connect lazily to the runner listening on the specified loopback port.
    pub fn new(port: u16) -> Self {
        Self {
            runner: HttpRunnerClient::new(port),
        }
    }

    /// Open a session without activating its app. Give the returned handle its own
    /// headers so opening another session cannot retarget an in-flight operation.
    pub async fn open_session(
        &self,
        bundle_id: String,
    ) -> Result<BindingSession, RunnerTransportError> {
        let mut runner = HttpRunnerClient::with_base(self.runner.base());
        let reply = runner
            .open_session(&SessionOpenRequest {
                bundle_id,
                activate: false,
            })
            .await?;
        runner.set_session_id(&reply.session_id);
        Ok(BindingSession {
            driver: Self { runner },
            id: reply.session_id,
        })
    }

    /// List open sessions on this runner.
    pub async fn list_sessions(&self) -> Result<SessionListResponse, RunnerTransportError> {
        self.runner.list_sessions().await
    }

    /// Read the accessibility or semantics tree.
    pub async fn tree(&self) -> Result<PerceivedTree, RunnerTransportError> {
        self.runner.get_tree(None).await
    }

    /// Read current system popups.
    pub async fn system_popups(&self) -> Result<Vec<SystemPopup>, RunnerTransportError> {
        self.runner.system_popups(None).await
    }

    /// Observe the screen and tap once on this connection.
    pub async fn tap_at_norm_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<(ScreenAtTouch, TapAtCoordResult), ExpectationFailure> {
        point_tap::tap(
            &self.runner,
            (nx, ny),
            || async {
                self.tree()
                    .await
                    .map(|t| t.root)
                    .map_err(transport_to_failure)
            },
            Settle::default(),
            |e| std::future::ready(transport_to_failure(e)),
        )
        .await
    }

    /// Tap an accessibility identifier.
    pub async fn tap_by_id(&self, id: &str) -> Result<bool, RunnerTransportError> {
        self.runner.tap_by_id(id).await
    }

    /// Type into the focused element.
    pub async fn input_text(&self, text: &str) -> Result<(), RunnerTransportError> {
        self.runner.input_text(text).await
    }

    /// Press a key without retaining the keyboard diagnostic snapshot.
    pub async fn press_key(&self, key: KeyName) -> Result<(), RunnerTransportError> {
        self.runner.press_key(key).await.map(|_| ())
    }

    /// Scroll once in the requested content direction.
    pub async fn swipe_once(&self, direction: SwipeDirection) -> Result<(), RunnerTransportError> {
        self.runner.swipe_once(direction).await
    }

    /// Swipe between two normalized points.
    pub async fn swipe_at_norm_coord(
        &self,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Result<(), RunnerTransportError> {
        self.runner.swipe_at_norm_coord(from, to).await
    }
}

/// A session and its scoped driver. Lifecycle requests carry the same ID
/// in their bodies that reads and actions carry in the Session-Id header.
pub struct BindingSession {
    driver: BindingDriver,
    id: String,
}

impl BindingSession {
    /// Runner-issued session identifier.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Read and act with this session's headers.
    pub fn driver(&self) -> &BindingDriver {
        &self.driver
    }

    fn lifecycle(&self) -> SessionAppLifecycleRequest {
        SessionAppLifecycleRequest {
            session_id: self.id.clone(),
            ..Default::default()
        }
    }

    /// Launch the session's app.
    pub async fn launch(&self) -> Result<(), RunnerTransportError> {
        self.driver
            .runner
            .launch_session_app(&self.lifecycle())
            .await
            .map(|_| ())
    }

    /// Terminate the session's app.
    pub async fn terminate(&self) -> Result<(), RunnerTransportError> {
        self.driver
            .runner
            .terminate_session_app(&self.lifecycle())
            .await
            .map(|_| ())
    }

    /// Relaunch the session's app.
    pub async fn relaunch(&self) -> Result<(), RunnerTransportError> {
        self.driver
            .runner
            .relaunch_session_app(&SessionRelaunchAppRequest {
                session_id: self.id.clone(),
            })
            .await
            .map(|_| ())
    }

    /// Renew the app's activation.
    pub async fn renew_activation(&self) -> Result<(), RunnerTransportError> {
        self.driver
            .runner
            .renew_session_activation(&SessionRenewActivationRequest {
                session_id: self.id.clone(),
            })
            .await
            .map(|_| ())
    }

    /// Close this session.
    pub async fn close(&self) -> Result<(), RunnerTransportError> {
        self.driver
            .runner
            .close_session(&SessionCloseRequest {
                session_id: self.id.clone(),
            })
            .await
            .map(|_| ())
    }
}
