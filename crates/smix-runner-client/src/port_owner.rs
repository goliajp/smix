use crate::{HttpRunnerClient, RunnerTransportError};

impl HttpRunnerClient {
    /// Whether the device may be reached now, asked by this call.
    pub(crate) fn may_reach(&self) -> Result<(), RunnerTransportError> {
        match &self.may_reach.0 {
            Some(check) => check().map_err(|source| RunnerTransportError::Preflight { source }),
            None => Ok(()),
        }
    }

    pub(crate) async fn preflight_port_owner(&self) -> Option<RunnerTransportError> {
        let check = self.owner_probe?;
        self.port_verdict
            .get_or_init(|| check(&self.client, &self.base, self.expected_device.as_deref()))
            .await
            .clone()
            .map(|source| RunnerTransportError::Preflight { source })
    }
}
