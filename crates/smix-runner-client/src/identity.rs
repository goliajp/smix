//! What a runner says it is, read off its `/health` answer.

use std::time::Duration;

use serde::Deserialize;

use crate::{HttpRunnerClient, RunnerTransportError, error_body};

/// The name the Android runner gives itself in `/health`. The Apple
/// runner's answer has no such field.
pub const ANDROID_RUNNER_NAME: &str = "smix-android-runner";

/// What the Apple runner reports as its version when `smix runner up` did
/// not hand it one.
const VERSION_NOT_KNOWN: &str = "unknown";

const IDENTITY_TIMEOUT: Duration = Duration::from_secs(2);

/// A runner's own account of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunnerIdentity {
    /// The version it reports; `None` when it reports none.
    pub version: Option<String>,
    /// The name it gives itself; only the Android runner gives one.
    pub runner: Option<String>,
}

impl RunnerIdentity {
    /// Read a `/health` body. A body that is not a JSON object names
    /// nothing, which is what a runner from before the fields existed says.
    #[must_use]
    pub fn from_health(body: &str) -> Self {
        #[derive(Deserialize, Default)]
        #[serde(rename_all = "camelCase")]
        struct Health {
            #[serde(default)]
            runner_version: Option<String>,
            #[serde(default)]
            runner: Option<String>,
        }
        let health: Health = serde_json::from_str(body).unwrap_or_default();
        RunnerIdentity {
            version: health
                .runner_version
                .filter(|v| !v.is_empty() && v != VERSION_NOT_KNOWN),
            runner: health.runner.filter(|r| !r.is_empty()),
        }
    }

    /// Whether the runner names itself the Android runner.
    #[must_use]
    pub fn is_android(&self) -> bool {
        self.runner.as_deref() == Some(ANDROID_RUNNER_NAME)
    }
}

impl HttpRunnerClient {
    /// `GET /health`, once, read for who answers: no retry, and no part in
    /// the liveness or port-owner checks.
    pub async fn identity(&self) -> Result<RunnerIdentity, RunnerTransportError> {
        let endpoint = "/health";
        let url = format!("{}{endpoint}", self.base());
        let res = self
            .client
            .get(&url)
            .timeout(IDENTITY_TIMEOUT)
            .send()
            .await
            .map_err(|source| RunnerTransportError::FetchFailed {
                endpoint: endpoint.to_string(),
                source,
            })?;
        let status = res.status();
        let body = res
            .text()
            .await
            .map_err(|source| RunnerTransportError::FetchFailed {
                endpoint: endpoint.to_string(),
                source,
            })?;
        if !status.is_success() {
            return Err(RunnerTransportError::NonSuccessStatus {
                endpoint: endpoint.to_string(),
                status: status.as_u16(),
                body: error_body(&body),
            });
        }
        Ok(RunnerIdentity::from_health(&body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(rel: &str) -> String {
        std::fs::read_to_string(format!("{}/../../{rel}", env!("CARGO_MANIFEST_DIR")))
            .expect("a runner source file")
    }

    /// The Android runner's `/health` body as its source builds it.
    #[test]
    fn the_android_runner_names_itself_and_its_version() {
        let wire = source("android-runner/app/src/main/kotlin/dev/smix/runner/GestureWire.kt");
        assert_eq!(
            wire.matches(&format!(r#".put("runner", "{ANDROID_RUNNER_NAME}")"#))
                .count(),
            1
        );
        assert_eq!(wire.matches(r#".put("runnerVersion", version)"#).count(), 1);
        let said = RunnerIdentity::from_health(
            r#"{"ok":true,"status":"ok","runner":"smix-android-runner","version":"27.0.0","runnerVersion":"27.0.0"}"#,
        );
        assert_eq!(said.version.as_deref(), Some("27.0.0"));
        assert!(said.is_android());
    }

    /// The Apple runner's `/health` body as its source builds it: a version
    /// and no name.
    #[test]
    fn the_apple_runner_gives_a_version_and_no_name() {
        let route = source("swift-bridge/Sources/SmixRunnerCore/HealthRoute.swift");
        assert_eq!(
            route
                .matches(r#""runnerVersion":"\(escapedVersion)",\"#)
                .count(),
            1
        );
        assert_eq!(route.matches(r#""runner":"#).count(), 0);
        assert_eq!(
            route
                .matches(&format!(
                    r#"environment["SMIX_RUNNER_VERSION"] ?? "{VERSION_NOT_KNOWN}""#
                ))
                .count(),
            1
        );
        let body = |version: &str| {
            format!(
                r#"{{"ok":true,"runnerVersion":"{version}","uptimeMs":12,"lastRequestAtMs":0,"sessionsOpen":0,"activationsTotal":0,"wireSchema":{{"supports":[1,2]}}}}"#
            )
        };
        let said = RunnerIdentity::from_health(&body("27.0.0"));
        assert_eq!(
            said,
            RunnerIdentity {
                version: Some("27.0.0".to_string()),
                runner: None
            }
        );
        assert!(!said.is_android());
        assert_eq!(RunnerIdentity::from_health(&body("unknown")).version, None);
    }

    #[test]
    fn a_body_from_before_the_fields_names_nothing() {
        let nothing = RunnerIdentity {
            version: None,
            runner: None,
        };
        let mut checked = 0;
        for body in [r#"{"ok":true}"#, "", "ok"] {
            assert_eq!(RunnerIdentity::from_health(body), nothing, "{body:?}");
            checked += 1;
        }
        assert_eq!(checked, 3);
    }
}
