//! A runner answering that it has no such route, and what is known about
//! why. The hint states what was read and no cause that was not.

use smix_runner_client::identity::{ANDROID_RUNNER_NAME, RunnerIdentity};
use smix_runner_client::{HttpRunnerClient, RunnerTransportError};

use smix_runner_wire::bring_up;
use smix_selector_resolver::failure::ExpectationFailure;

use crate::traits::Platform;

const OURS: &str = env!("CARGO_PKG_VERSION");

fn replace_runner(driving: Option<Platform>) -> &'static str {
    match driving {
        Some(Platform::Ios) => bring_up::REPLACE_RUNNER_IOS,
        Some(Platform::Android) => bring_up::REPLACE_RUNNER_ANDROID,
        None => bring_up::REPLACE_RUNNER,
    }
}

/// The route `e` says the runner does not have; `None` for any other error.
///
/// The Apple runner's server answers a path, or a method on a path, that it
/// does not serve with a 404 and no body; the Android runner's with a 501
/// naming `not_implemented`. Neither server tells the two cases apart. An
/// answer a route itself gave carries that route's own body. The route is
/// the path asked, without its query.
pub(crate) fn route(e: &RunnerTransportError) -> Option<&str> {
    let RunnerTransportError::NonSuccessStatus {
        endpoint,
        status,
        body,
    } = e
    else {
        return None;
    };
    let absent = match status {
        404 => body.is_empty(),
        501 => body.contains(r#""error":"not_implemented""#),
        _ => false,
    };
    absent.then(|| endpoint.split('?').next().unwrap_or(endpoint))
}

/// A runner call that failed, and whether asking again can end otherwise:
/// a runner that has no such route has none the next time either, and a
/// request that was kept from being sent is kept again.
pub(crate) enum Refused {
    Lasting(ExpectationFailure),
    Otherwise(ExpectationFailure),
}

impl From<Refused> for ExpectationFailure {
    fn from(refused: Refused) -> Self {
        match refused {
            Refused::Lasting(failure) | Refused::Otherwise(failure) => failure,
        }
    }
}

/// What is known about the runner that gave the answer.
#[derive(Debug)]
pub(crate) enum Said {
    /// Nobody asked: the caller holds no connection to ask on.
    NotAsked,
    /// `/health` was asked and the read failed, in the read's own words.
    Unread(String),
    Read(RunnerIdentity),
}

fn causes_not_known(driving: Option<Platform>, ours: &str) -> String {
    let replace = replace_runner(driving);
    format!(
        "It may be a runner of another version than this smix {ours}: `smix status` \
         shows what is up, and {replace} brings up the one this smix ships. Or it may be \
         the other platform's runner on this port: name the device with `--device <device>`, \
         or pass `--platform ios` or `--platform android`."
    )
}

/// The hint for a runner that has no `route`, driven as `driving` by a
/// smix of version `ours`.
pub(crate) fn words(route: &str, driving: Option<Platform>, said: &Said, ours: &str) -> String {
    let observed = format!(
        "the runner answered that it has no `{route}` route: the answer its server gives \
         for a path, or a method on a path, that it does not serve."
    );
    let known = match said {
        Said::NotAsked => format!(
            "What the runner is was not read here. {}",
            causes_not_known(driving, ours)
        ),
        Said::Unread(why) => format!(
            "Asking its `/health` what it is failed ({why}), so the cause is not known. {}",
            causes_not_known(driving, ours)
        ),
        Said::Read(id) if id.is_android() && driving == Some(Platform::Ios) => format!(
            "Its `/health` says it is the Android runner (`{ANDROID_RUNNER_NAME}`), and this \
             command is driving it as an Apple device. Name the device with \
             `--device <serial>`, or pass `--platform android`."
        ),
        Said::Read(id) if !id.is_android() && driving == Some(Platform::Android) => format!(
            "Its `/health` does not name it `{ANDROID_RUNNER_NAME}`, as the Android runner's \
             does, and this command is driving it as an Android device. If this port is an \
             Apple runner's, name the device with `--device <udid>`, or pass `--platform ios`."
        ),
        Said::Read(RunnerIdentity { version: None, .. }) => format!(
            "Its `/health` gives no version, so the cause is not known. {}",
            causes_not_known(driving, ours)
        ),
        Said::Read(
            id @ RunnerIdentity {
                version: Some(theirs),
                ..
            },
        ) if theirs != ours => format!(
            "Its `/health` says it is runner {theirs}; this smix is {ours}. Bring up the \
             runner this smix ships: {}, and run the step again.",
            // only the Android runner names itself
            replace_runner(if id.is_android() {
                Some(Platform::Android)
            } else {
                driving
            })
        ),
        Said::Read(RunnerIdentity {
            version: Some(theirs),
            ..
        }) => format!(
            "Its `/health` says it is runner {theirs}, the same version as this smix: this \
             runner build does not serve `{route}`."
        ),
    };
    format!("{observed} {known}")
}

/// The hint for `e` where nothing can be asked; `None` when `e` is not a
/// runner saying it has no such route.
pub(crate) fn hint_unasked(e: &RunnerTransportError) -> Option<String> {
    route(e).map(|r| words(r, None, &Said::NotAsked, OURS))
}

/// The hint for `e`, after asking the runner once what it is; `None`, and
/// nothing asked, when `e` is not a runner saying it has no such route.
pub(crate) async fn hint(
    runner: &HttpRunnerClient,
    driving: Option<Platform>,
    e: &RunnerTransportError,
) -> Option<String> {
    let route = route(e)?;
    let said = match runner.identity().await {
        Ok(id) => Said::Read(id),
        Err(unread) => Said::Unread(unread.to_string()),
    };
    Some(words(route, driving, &said, OURS))
}

/// The failure `to_failure` gives for `e`; when `e` is a runner saying it
/// has no such route, with the hint from asking the runner what it is.
/// `driving` is `None` for a caller that does not say which platform it
/// drives.
pub(crate) async fn asked(
    runner: &HttpRunnerClient,
    driving: Option<Platform>,
    e: RunnerTransportError,
    to_failure: impl FnOnce(RunnerTransportError) -> ExpectationFailure,
) -> ExpectationFailure {
    let read = hint(runner, driving, &e).await;
    let mut failure = to_failure(e);
    failure.hint = read.or(failure.hint);
    failure
}

impl crate::IosDriver {
    pub(crate) async fn failed_as(
        &self,
        e: RunnerTransportError,
        to_failure: impl FnOnce(RunnerTransportError) -> ExpectationFailure,
    ) -> ExpectationFailure {
        asked(self.runner(), Some(Platform::Ios), e, to_failure).await
    }

    pub(crate) async fn failed(&self, e: RunnerTransportError) -> ExpectationFailure {
        self.failed_as(e, crate::transport_to_failure).await
    }

    /// [`Self::failed`], kept apart by whether a poll may ask again.
    pub(crate) async fn refused(&self, e: RunnerTransportError) -> Refused {
        let lasting = route(&e).is_some() || matches!(e, RunnerTransportError::Preflight { .. });
        let failure = self.failed(e).await;
        if lasting {
            Refused::Lasting(failure)
        } else {
            Refused::Otherwise(failure)
        }
    }

    /// `sent`, or the failure its error is.
    pub(crate) async fn told<T: Send>(
        &self,
        sent: Result<T, RunnerTransportError>,
    ) -> Result<T, ExpectationFailure> {
        match sent {
            Ok(done) => Ok(done),
            Err(e) => Err(self.failed(e).await),
        }
    }
}

impl crate::AndroidDriver {
    pub(crate) async fn failed_as(
        &self,
        e: RunnerTransportError,
        to_failure: impl FnOnce(RunnerTransportError) -> ExpectationFailure,
    ) -> ExpectationFailure {
        asked(self.runner(), Some(Platform::Android), e, to_failure).await
    }

    /// The failure of the runner call `method` made.
    pub(crate) async fn failed(&self, method: &str, e: RunnerTransportError) -> ExpectationFailure {
        self.failed_as(e, |e| crate::android::runner_failure(method, e))
            .await
    }

    /// `sent`, or the failure its error is, named by `method`.
    pub(crate) async fn told<T: Send>(
        &self,
        method: &str,
        sent: Result<T, RunnerTransportError>,
    ) -> Result<T, ExpectationFailure> {
        match sent {
            Ok(done) => Ok(done),
            Err(e) => Err(self.failed(method, e).await),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OBSERVED: &str = "the runner answered that it has no `/scroll-screen` route: the answer \
        its server gives for a path, or a method on a path, that it does not serve.";
    const EITHER: &str = "`smix runner down --device <device>`, then `smix runner up --device \
        <device> --app <bundle-id>` (with `--platform android` for an Android device that is not \
        registered)";
    const APPLE: &str = "`smix runner down --device <device>`, then `smix runner up --device \
        <device> --app <bundle-id>`";
    const ANDROID: &str = "`smix runner down --device <device>`, then `smix runner up --device \
        <device> --platform android --app <bundle-id>`";

    fn not_known(replace: &str) -> String {
        format!(
            "It may be a runner of another version than this smix 27.0.0: `smix status` shows \
             what is up, and {replace} brings up the one this smix ships. Or it may be the other \
             platform's runner on this port: name the device with `--device <device>`, or pass \
             `--platform ios` or `--platform android`."
        )
    }

    /// The two runners' `/health` bodies, in the shapes their sources build.
    fn apple(version: &str) -> Said {
        Said::Read(RunnerIdentity::from_health(&format!(
            r#"{{"ok":true,"runnerVersion":"{version}","uptimeMs":12,"lastRequestAtMs":0,"sessionsOpen":0,"activationsTotal":0,"wireSchema":{{"supports":[1,2]}}}}"#
        )))
    }

    fn android(version: &str) -> Said {
        Said::Read(RunnerIdentity::from_health(&format!(
            r#"{{"ok":true,"status":"ok","runner":"smix-android-runner","version":"{version}","runnerVersion":"{version}"}}"#
        )))
    }

    fn told(driving: Option<Platform>, said: &Said) -> String {
        words("/scroll-screen", driving, said, "27.0.0")
    }

    #[test]
    fn what_was_not_asked_is_given_as_possibilities() {
        assert_eq!(
            told(None, &Said::NotAsked),
            format!(
                "{OBSERVED} What the runner is was not read here. {}",
                not_known(EITHER)
            )
        );
    }

    #[test]
    fn a_health_read_that_failed_is_said_and_the_cause_left_open() {
        let said = Said::Unread("runner /health returned status 404: ".to_string());
        assert_eq!(
            told(Some(Platform::Ios), &said),
            format!(
                "{OBSERVED} Asking its `/health` what it is failed (runner /health returned \
                 status 404: ), so the cause is not known. {}",
                not_known(APPLE)
            )
        );
    }

    #[test]
    fn an_android_runner_driven_as_an_apple_device_is_told_to_name_the_device() {
        assert_eq!(
            told(Some(Platform::Ios), &android("27.0.0")),
            format!(
                "{OBSERVED} Its `/health` says it is the Android runner \
                 (`smix-android-runner`), and this command is driving it as an Apple device. \
                 Name the device with `--device <serial>`, or pass `--platform android`."
            )
        );
        // an older Android runner is the other platform's runner first
        assert_eq!(
            told(Some(Platform::Ios), &android("26.16.0")),
            told(Some(Platform::Ios), &android("27.0.0"))
        );
    }

    #[test]
    fn a_runner_not_named_android_driven_as_android_is_told_what_health_lacks() {
        assert_eq!(
            told(Some(Platform::Android), &apple("27.0.0")),
            format!(
                "{OBSERVED} Its `/health` does not name it `smix-android-runner`, as the \
                 Android runner's does, and this command is driving it as an Android device. \
                 If this port is an Apple runner's, name the device with `--device <udid>`, or \
                 pass `--platform ios`."
            )
        );
    }

    #[test]
    fn a_runner_that_gives_no_version_leaves_the_cause_open() {
        assert_eq!(
            told(Some(Platform::Ios), &apple("unknown")),
            format!(
                "{OBSERVED} Its `/health` gives no version, so the cause is not known. \
                 {}",
                not_known(APPLE)
            )
        );
    }

    #[test]
    fn a_runner_of_another_version_is_given_both_versions() {
        let mut checked = 0;
        for (driving, said, replace) in [
            (Some(Platform::Ios), apple("26.16.0"), APPLE),
            (Some(Platform::Android), android("26.16.0"), ANDROID),
            (None, apple("26.16.0"), EITHER),
            (None, android("26.16.0"), ANDROID),
        ] {
            assert_eq!(
                told(driving, &said),
                format!(
                    "{OBSERVED} Its `/health` says it is runner 26.16.0; this smix is 27.0.0. \
                     Bring up the runner this smix ships: {replace}, and run the step again."
                )
            );
            checked += 1;
        }
        assert_eq!(checked, 4);
    }

    #[test]
    fn a_runner_of_this_version_is_not_given_a_cause() {
        let mut checked = 0;
        for (driving, said) in [
            (Platform::Ios, apple("27.0.0")),
            (Platform::Android, android("27.0.0")),
        ] {
            assert_eq!(
                told(Some(driving), &said),
                format!(
                    "{OBSERVED} Its `/health` says it is runner 27.0.0, the same version as \
                     this smix: this runner build does not serve `/scroll-screen`."
                )
            );
            checked += 1;
        }
        assert_eq!(checked, 2);
    }

    #[test]
    fn only_a_server_s_own_no_such_route_is_read_as_one() {
        let status = |status: u16, body: &str| RunnerTransportError::NonSuccessStatus {
            endpoint: "/fill".to_string(),
            status,
            body: body.to_string(),
        };
        let not_implemented = r#"{"error":"not_implemented","route":"/fill","method":"POST"}"#;
        assert_eq!(route(&status(404, "")), Some("/fill"));
        assert_eq!(route(&status(501, not_implemented)), Some("/fill"));
        let with_a_query = RunnerTransportError::NonSuccessStatus {
            endpoint: "/tree?hollow=@probe".to_string(),
            status: 404,
            body: String::new(),
        };
        assert_eq!(route(&with_a_query), Some("/tree"));
        let mut checked = 0;
        for (code, body) in [
            (404, r#"{"ok":false,"error":"not_found"}"#),
            (404, "no such route"),
            (501, r#"{"error":"internal_error","message":"x"}"#),
            (500, ""),
        ] {
            assert_eq!(route(&status(code, body)), None, "{code} {body}");
            checked += 1;
        }
        assert_eq!(checked, 4);
    }
}
