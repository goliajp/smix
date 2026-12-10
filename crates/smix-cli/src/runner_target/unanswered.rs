//! A phone's screen asked of its runner, with a runner that is not there
//! said the way every other command says it.

use crate::CliError;
use crate::outcome::Failure;
use smix_capsule::runner::ScreenshotError;
use smix_error::{Cause, FailureCode};

/// Whether a failure's sentence says no runner answered on the port the
/// command dialled. A failure reaches the exit as its sentence, the runner
/// client's included, so this is where the one cause of it is written:
/// nothing listens on a port of the machine smix runs on, and neither the
/// device nor the app was asked anything.
pub(crate) fn said_by(error: &str) -> bool {
    error.contains(smix_runner_client::NEVER_ANSWERED)
}

/// Whose failure it is when no runner answered.
pub(crate) const CAUSE: Cause = Cause::Host;

/// The screen of the phone whose runner is on `port`.
pub(crate) fn phone_screen(port: u16) -> Result<Vec<u8>, CliError> {
    smix_capsule::runner::screenshot(port).map_err(|e| match e {
        // nothing listens on that port of this machine. The sentence starts
        // as the runner client's does: the exit code is read from it
        ScreenshotError::NoRunner { .. } => {
            let said = format!(
                "{} http://127.0.0.1:{port}: {e}",
                smix_runner_client::NEVER_ANSWERED
            );
            CliError::Failed {
                failure: Box::new(Failure::said(CAUSE, FailureCode::DriverError, said.clone())),
                said,
            }
        }
        ScreenshotError::Refused { .. }
        | ScreenshotError::Empty
        | ScreenshotError::Truncated(_) => CliError::Other(e.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::said_by;

    /// A port nothing listens on: taken from the system, then given back.
    fn free_port() -> u16 {
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        l.local_addr().unwrap().port()
    }

    /// The exit code is read from the sentence, so each way the real
    /// client says nothing answered has to be a sentence this reads.
    #[tokio::test]
    async fn every_way_the_client_says_no_runner_answered_is_read_as_one() {
        let client = smix_runner_client::HttpRunnerClient::new(free_port());
        let probed = client
            .ensure_reachable()
            .await
            .expect_err("nothing listens there")
            .to_string();
        let asked = client
            .display()
            .await
            .expect_err("nothing listens there")
            .to_string();
        let connected = match smix_sdk::App::connect_to_runner(free_port(), None).await {
            Ok(_) => panic!("nothing listens there"),
            Err(e) => e.to_string(),
        };
        let mut read = 0;
        for said in [probed, asked, connected] {
            assert!(
                said.contains(smix_runner_client::NEVER_ANSWERED),
                "a runner that never answered is said in other words: {said}"
            );
            assert!(said_by(&said), "{said}");
            read += 1;
        }
        assert_eq!(read, 3);
    }

    #[test]
    fn a_runner_that_answered_is_not_read_as_one_that_never_did() {
        let refused = smix_runner_client::RunnerTransportError::NonSuccessStatus {
            endpoint: "/hide-keyboard".into(),
            status: 500,
            body: "refused".into(),
        };
        assert!(!said_by(&refused.to_string()), "{refused}");
    }
}
