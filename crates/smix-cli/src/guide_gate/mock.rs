use super::*;

/// A 1x1 truecolour PNG, generated once and pasted here.
///
/// Small enough to read at a glance and real enough to decode, which
/// is the whole requirement: the frame comparison only needs two
/// decodable images.
pub(super) const ONE_PIXEL_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x60, 0x60, 0x60, 0x00,
    0x00, 0x00, 0x04, 0x00, 0x01, 0xf6, 0x17, 0x38, 0x55, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

/// A device call an example reached, kept so the second arm can re-judge
/// it against the boundary rules.
#[derive(Clone, Debug)]
pub enum MockCall {
    /// `POST /tap` with a mode — the runner-side route.
    TapWithMode(Selector, smix_sdk::TapMode),
    /// `POST /tap-by-id`.
    TapXcui(String),
    /// Host-resolved tap; never reaches a selector-carrying route.
    Tap(Selector),
    DoubleTap(Selector),
    LongPress(Selector),
    /// Everything a launch put on the wire, joined — enough to ask
    /// whether a configured value reached the device at all.
    Launch(String),
}

/// Records what an example asked the device to do, and says yes to
/// everything but the element a loop waits on, which [`MockScreen`]
/// answers for.
///
/// Saying yes is deliberate: the question is whether the example is
/// *admissible*, not whether a particular screen happens to satisfy it.
/// A mock that failed on absent elements would report every example as
/// broken and prove nothing.
///
/// Close in shape to the mock in smix-adapter-maestro's tests, and not
/// shared with it: a `tests/` directory cannot be imported across
/// crates. This duplicates a mock, not a contract — the contract stays
/// in one place, which is why the second arm calls the real guard
/// rather than re-stating it.
#[derive(Default)]
pub struct MockApp {
    pub calls: Mutex<Vec<MockCall>>,
    /// What the example asserts must never appear, by
    /// `describe_selector`. "Yes to everything" answers `find` with
    /// "it is there" so a `when: { visible }` block runs; for a
    /// `neverVisible` target the yes is "it stayed away", as
    /// `wait_for_not_visible` already answers — otherwise the mock would
    /// answer a negative question with a positive one.
    pub absent: std::collections::HashSet<String>,
    pub screen: MockScreen,
}

/// Every `neverVisible` target in a flow, inner steps included.
pub(super) fn never_visible_targets(
    steps: &[smix_adapter_maestro::Step],
    out: &mut std::collections::HashSet<String>,
) {
    for step in steps {
        match step {
            smix_adapter_maestro::Step::NeverVisible(smix_adapter_maestro::NeverVisibleArgs {
                selector,
                during,
                ..
            }) => {
                out.insert(smix_sdk::describe_selector(selector));
                never_visible_targets(during, out);
            }
            smix_adapter_maestro::Step::RunFlowInline(
                smix_adapter_maestro::RunFlowInlineArgs { steps, .. },
            ) => {
                never_visible_targets(steps, out);
            }
            _ => {}
        }
    }
}

impl MockCall {
    /// How a failure names this call.
    ///
    /// The dispatch mode is the point of half these examples — an
    /// `id` selector is fine on the default path and refused on the
    /// runner-side one — so a message that omitted it would send the
    /// reader back to the guide to work out which they were looking at.
    pub(super) fn describe(&self) -> String {
        match self {
            MockCall::TapWithMode(s, mode) => format!(
                "tapOn {} (dispatch: {})",
                smix_sdk::describe_selector(s),
                match mode {
                    smix_sdk::TapMode::Resolve => "resolve",
                    smix_sdk::TapMode::ResolveAndTap => "xcui",
                    smix_sdk::TapMode::DaemonProxySynthesize => "daemonProxy",
                }
            ),
            MockCall::TapXcui(id) => format!("tap-by-id {id}"),
            MockCall::Tap(s) => format!("tapOn {} (host-resolved)", smix_sdk::describe_selector(s)),
            MockCall::DoubleTap(s) => format!("doubleTapOn {}", smix_sdk::describe_selector(s)),
            MockCall::LongPress(s) => format!("longPressOn {}", smix_sdk::describe_selector(s)),
            MockCall::Launch(what) => format!("launch {what}"),
        }
    }
}

impl MockApp {
    pub(super) fn record(&self, call: MockCall) {
        self.calls.lock().expect("mock lock").push(call);
    }
}

/// A launch read back with `app` in front.
pub(super) fn in_front(app: &str) -> smix_sdk::lifecycle_read::LaunchRead {
    smix_sdk::lifecycle_read::LaunchRead {
        verdict: Ok(()),
        running: Some(app.to_string()),
        front: Some(app.to_string()),
        read_through: vec!["the mock"],
        over: None,
        took: std::time::Duration::ZERO,
        read_once: false,
    }
}
