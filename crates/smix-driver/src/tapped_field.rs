use smix_runner_client::{HttpRunnerClient, InputDispatchMode};
use smix_runner_wire::typed::{Tapped, TappedSaid};

/// The identity carried by the request and how the driver chose it.
pub(crate) struct TappedField {
    pub(crate) identity: Option<Tapped>,
    pub(crate) said: TappedSaid,
}

impl TappedField {
    pub(crate) const NOT_ASKED: Self = Self {
        identity: None,
        said: TappedSaid::NotAsked,
    };

    pub(crate) fn named(runner: &HttpRunnerClient, identity: Option<Tapped>) -> Self {
        if runner.input_dispatch_mode() == Some(InputDispatchMode::KeyEvents) {
            return Self::NOT_ASKED;
        }
        let said = if identity.is_some() {
            TappedSaid::Sent
        } else {
            TappedSaid::NothingToNameIt
        };
        Self { identity, said }
    }
}
