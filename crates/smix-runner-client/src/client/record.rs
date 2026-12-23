use crate::*;

impl HttpRunnerClient {
    /// `POST /record/start` — begin recording.
    pub async fn start_record(&self) -> Result<(), RunnerTransportError> {
        let body: OkEnvelope = self
            .json_post("/record/start", &serde_json::json!({}), None)
            .await?;
        body.require_ok("/record/start")?;
        Ok(())
    }

    /// `GET /record/poll` — drain recorded events.
    pub async fn poll_record(&self) -> Result<Vec<RecordedEvent>, RunnerTransportError> {
        #[derive(Deserialize)]
        struct Envelope {
            events: Vec<RecordedEvent>,
        }
        let env: Envelope = self.json_get("/record/poll", None).await?;
        Ok(env.events)
    }

    /// `POST /record/stop` — stop recording, drain final events.
    pub async fn stop_record(&self) -> Result<Vec<RecordedEvent>, RunnerTransportError> {
        #[derive(Deserialize)]
        struct Envelope {
            events: Vec<RecordedEvent>,
        }
        let env: Envelope = self
            .json_post("/record/stop", &serde_json::json!({}), None)
            .await?;
        Ok(env.events)
    }

    /// `POST /record/stop` reading events as raw IRAction JSON, for runners
    /// that emit IRAction directly (Android). The iOS `stop_record` above reads
    /// `RecordedEvent` (raw AX codes); reading IRAction through that shape would
    /// swallow `kind` / `selector` into its `extra`, so this keeps them raw
    /// `Value`s for the record -> generate glue to hand to the generator.
    pub async fn stop_record_actions(
        &self,
    ) -> Result<Vec<serde_json::Value>, RunnerTransportError> {
        let env: RecordStopEnvelope = self
            .json_post("/record/stop", &serde_json::json!({}), None)
            .await?;
        Ok(env.events)
    }
}
