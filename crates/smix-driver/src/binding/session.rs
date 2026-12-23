//! A session opened through a binding, and its app's lifecycle.

use super::BindingDriver;
use smix_runner_client::RunnerTransportError;
use smix_runner_wire::{
    SessionAppLifecycleRequest, SessionCloseRequest, SessionRelaunchAppRequest,
    SessionRenewActivationRequest,
};

/// A session and its scoped driver. Lifecycle requests carry the same ID
/// in their bodies that reads and actions carry in the Session-Id header.
pub struct BindingSession {
    pub(super) driver: BindingDriver,
    pub(super) id: String,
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
