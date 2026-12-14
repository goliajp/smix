//! Which scheme builds the runner for a simulator.
//!
//! One scheme, `SmixRunner`, builds for iPhone, iPad, Vision Pro and Apple
//! TV: xcodebuild reads the platform from the destination. A watch app
//! cannot be one of a multiplatform target's destinations, so the watch
//! runner is its own pair of targets under `SmixRunnerWatch`.

/// The scheme a phone's runner is built with.
pub const PHONE: &str = "SmixRunner";

/// The scheme for `udid`: `SmixRunnerWatch` for a watchOS simulator,
/// `SmixRunner` for everything else — including a device simctl does not
/// list, such as a phone, which the other scheme has always built.
#[must_use]
pub fn for_device(udid: &str) -> &'static str {
    scheme(
        smix_simctl::devices::runtime_for_device(udid)
            .ok()
            .flatten()
            .as_deref(),
    )
}

fn scheme(runtime: Option<&str>) -> &'static str {
    if runtime.is_some_and(|runtime| runtime.contains("SimRuntime.watchOS")) {
        "SmixRunnerWatch"
    } else {
        PHONE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_watch_needs_the_separate_scheme() {
        assert_eq!(
            scheme(Some("com.apple.CoreSimulator.SimRuntime.watchOS-27-2")),
            "SmixRunnerWatch"
        );
        assert_eq!(
            scheme(Some("com.apple.CoreSimulator.SimRuntime.tvOS-27-2")),
            "SmixRunner"
        );
        assert_eq!(scheme(None), "SmixRunner");
    }
}
