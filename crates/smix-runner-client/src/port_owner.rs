use crate::{HttpRunnerClient, RunnerTransportError};

impl HttpRunnerClient {
    pub(crate) async fn preflight_port_owner(&self) -> Option<RunnerTransportError> {
        let check = self.owner_probe?;
        self.port_verdict
            .get_or_init(|| check(&self.client, &self.base, self.expected_device.as_deref()))
            .await
            .clone()
            .map(|reason| RunnerTransportError::WrongDevice { reason })
    }
}
