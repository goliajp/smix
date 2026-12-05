use crate::*;

/// Which reader answered a perception request.
///
/// smix has one perception primitive and two things that can satisfy it: the
/// accessibility tree it has always read, and the UI toolkit's own semantics
/// tree, read in the app's process when the app opted in. The two do not see
/// the same screen — with a Compose dialog open the accessibility path sees
/// none of the app while the probe sees all of it — so an answer that does
/// not say which one produced it is an answer a caller cannot weigh.
///
/// Named for the reader rather than the platform: both platforms can answer
/// from either, and a field spelling `Android` would describe the device
/// instead of the evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TreeSource {
    /// The accessibility tree. Always available; a projection of whatever
    /// the UI toolkit knows, and on Compose a lossy one.
    #[serde(rename = "a11y")]
    Accessibility,
    /// The toolkit's own semantics tree, from the in-process probe, for the
    /// app's windows — and the accessibility tree for every window that is
    /// not the app's (the keyboard, the system bars, another app's dialog),
    /// which the probe cannot see from inside the app.
    Semantics,
}

impl TreeSource {
    /// The spelling that goes on the wire and into `--json`.
    pub fn as_str(self) -> &'static str {
        match self {
            TreeSource::Accessibility => "a11y",
            TreeSource::Semantics => "semantics",
        }
    }

    /// What this reader is known not to see, for a caller holding its answer.
    ///
    /// `None` is a claim, not a default: a reader that grows a blind spot
    /// has to come back here and say so, and the test for this asserts the
    /// claim rather than accepting silence.
    pub fn limitation(self) -> Option<&'static str> {
        match self {
            TreeSource::Accessibility => Some(
                "reads one window, and a Compose dialog composes into its own \
                 — with one open, nothing of the app is in this tree. Add \
                 `debugImplementation(\"jp.golia.smix:smix-probe\")` to the \
                 app's debug build to read the semantics tree instead.",
            ),
            TreeSource::Semantics => None,
        }
    }
}

/// A tree, and which reader produced it.
///
/// `get_tree` returns this rather than a bare root because a caller that can
/// hold the answer without the source is a caller that will — and then a
/// screen the accessibility path went blind on looks like a screen with
/// nothing on it. Taking the field away from callers is a breaking change
/// on purpose: the compiler asking every call site "which reader was this?"
/// is the whole mechanism.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PerceivedTree {
    /// Which reader answered. First on the wire so a reader of the JSON
    /// meets it before the tree rather than after several thousand nodes.
    pub source: TreeSource,
    /// The tree it produced.
    pub root: A11yNode,
}

impl PerceivedTree {
    /// What to tell a reader who is about to act on this, or `None` when
    /// the reader that answered has nothing to warn about.
    pub fn caveat(&self) -> Option<String> {
        self.source.limitation().map(|why| {
            format!(
                "this tree came from the {} reader, which {}",
                self.source.as_str(),
                why
            )
        })
    }
}

/// What to do while waiting for the screen to settle.
///
/// smix has always polled: every 250 ms it asks whether a selector resolves
/// yet, and between those asks it knows nothing. Compose knows directly —
/// whether a frame still has measure or layout outstanding is a question it
/// can answer — and the probe puts that answer within reach.
///
/// Kept as a plan rather than a duration so the difference is visible at the
/// call site. A number alone would make "the screen told me" and "I guessed
/// 250 ms" the same value, which is the shape this release keeps finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitPlan {
    /// The screen says it has no layout work outstanding. Stop waiting.
    Settled,
    /// The screen says it is still working. Wait to be told again.
    AskAgainWhenTold,
    /// Nothing is there to ask, so ask the old way, this often.
    PollEvery(u64),
}

impl WaitPlan {
    /// Why this plan and not a better one, or `None` when it is the best one.
    pub fn why(self) -> Option<&'static str> {
        match self {
            WaitPlan::PollEvery(_) => Some(
                "no probe answered, so this waits by asking again rather than \
                 by being told. Add `debugImplementation(\"jp.golia.smix:\
                 smix-probe\")` to the app's debug build and the screen \
                 reports when it has settled.",
            ),
            WaitPlan::Settled | WaitPlan::AskAgainWhenTold => None,
        }
    }
}

/// Turns what the probe said (or did not say) into a plan.
pub struct WaitStrategy;

impl WaitStrategy {
    /// The interval smix has polled at since it existed. Not a tuning knob:
    /// a fallback that quietly changed the cadence would be a different
    /// product for everyone without the probe.
    pub const LEGACY_POLL_MS: u64 = 250;

    /// `None` means no probe answered — which is not the same as a probe
    /// answering "busy", and the two want different plans.
    pub fn decide(idle: Option<bool>) -> WaitPlan {
        match idle {
            Some(true) => WaitPlan::Settled,
            Some(false) => WaitPlan::AskAgainWhenTold,
            None => WaitPlan::PollEvery(Self::LEGACY_POLL_MS),
        }
    }
}

/// What the runner found when it asked the app for a probe.
///
/// Three answers, not two. "Present and busy", "present and settled" and
/// "not there at all" want different waits, and collapsing the third into
/// either of the first two is how a fallback stops being visible.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProbeStatus {
    /// Whether the app under test carries the probe.
    pub present: bool,
    /// Why not, when it is not. Absent when it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// The probe's wire version, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// How many Compose roots it can see. Zero with a probe present means
    /// the app has no Compose on screen — a different thing from no probe.
    #[serde(default)]
    pub roots: u32,
    /// Whether the screen has settled (see [`settled`]). `None` when there
    /// is no probe to ask, or one too old to say.
    #[serde(default)]
    pub idle: Option<bool>,
}

/// `/probe` as the runner sends it: the status, and the three readings the
/// host turns into `idle`. The runner passes the numbers on rather than a
/// verdict, so the threshold lives in one place, here.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProbeSaid {
    #[serde(flatten)]
    status: ProbeStatus,
    quiet_ms: Option<i64>,
    sample_late_ms: Option<i64>,
    frames_pending: Option<bool>,
}

impl ProbeSaid {
    pub(crate) fn status(self) -> ProbeStatus {
        let idle = settled(self.quiet_ms, self.sample_late_ms, self.frames_pending);
        ProbeStatus {
            idle: if self.status.present { idle } else { None },
            ..self.status
        }
    }
}

/// How long the semantics tree has to have held still.
pub const SETTLED_AFTER_MS: i64 = 300;
/// How late the probe's sampler may be and its stillness still count:
/// two of its 50 ms ticks.
pub const SAMPLER_ON_TIME_MS: i64 = 100;

/// Whether the screen has settled, from what the probe reported.
///
/// `None` from a probe too old to say how late its sampler is: its
/// stillness ran on the wall clock and could not tell a starved app from a
/// still one, so it is no answer. Otherwise settled only when the tree has
/// held still long enough, the sampler that saw it is on time, and no
/// animation is waiting for a frame — an unchanged tree between two frames
/// of a fling on a starved device is a pause, not the end.
#[must_use]
pub fn settled(
    quiet_ms: Option<i64>,
    sample_late_ms: Option<i64>,
    frames_pending: Option<bool>,
) -> Option<bool> {
    let late = sample_late_ms?;
    let quiet = quiet_ms?;
    Some(
        quiet >= SETTLED_AFTER_MS
            && (0..=SAMPLER_ON_TIME_MS).contains(&late)
            && frames_pending != Some(true),
    )
}

impl ProbeStatus {
    /// The wait this status implies.
    pub fn plan(&self) -> WaitPlan {
        WaitStrategy::decide(if self.present { self.idle } else { None })
    }
}

/// Whether a resolved element may be tapped.
#[derive(Debug, PartialEq, Eq)]
pub enum TouchVerdict {
    /// Go ahead — either it is touchable, or nobody said otherwise.
    Proceed,
    /// It is there and cannot be reached. Carries what to tell the caller.
    Refuse(String),
}

/// Turn what the runner said about hit-testing into a decision.
///
/// Three inputs, not two. `None` means the runner did not answer — an older
/// one that predates the field — and treating that as "cannot be touched"
/// would take tapping away from everyone who has not upgraded. Being wrong
/// towards Proceed leaves smix where it has always been; being wrong the
/// other way is a silent, total regression.
pub fn touch_verdict(hittable: Option<bool>) -> TouchVerdict {
    match hittable {
        Some(false) => TouchVerdict::Refuse(
            "the element is in the tree and cannot be touched where it is — \
             something is on top of it, usually a modal or a sheet. Dismiss \
             what is covering it first; a tap sent anyway would be swallowed \
             and reported as a success."
                .to_string(),
        ),
        Some(true) | None => TouchVerdict::Proceed,
    }
}
