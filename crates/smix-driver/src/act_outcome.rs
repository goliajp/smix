use crate::looked::Unverified;
use crate::*;
use smix_error::FailureCode;
use smix_runner_wire::ReadValue;

/// What an act did, as opposed to what it attempted.
///
/// The act surface returned `Result<(), ExpectationFailure>` — success
/// was the absence of an error — so nothing could report where a touch
/// actually went. `POST /tap` had carried a rich result all along and
/// the driver discarded it at three call sites; the default path never
/// asked at all.
///
/// `observed` travels even when `verdict` is `Confirmed`, because the
/// verdict cannot see occlusion and the chain can: a caller looking at
/// a scrim next to their button knows something the verdict does not.
#[derive(Clone, Debug, PartialEq)]
pub struct ActOutcome {
    /// The element the selector resolved to, when it resolved to one.
    pub target: Option<HitElement>,
    /// Named elements containing the point, innermost first.
    pub observed: Vec<HitElement>,
    /// Whether the act landed where it aimed.
    pub verdict: ActVerdict,
}

impl ActOutcome {
    /// An act that reached the device with nothing to say about aim.
    ///
    /// Used by paths that dispatch without resolving a target — a raw
    /// coordinate tap has no element to have missed.
    #[must_use]
    pub fn unjudged() -> Self {
        ActOutcome {
            target: None,
            observed: Vec::new(),
            verdict: ActVerdict::Unconfirmable(
                "this path dispatches without resolving a target element".into(),
            ),
        }
    }
}

/// Does a tap that landed outside its target fail the step?
///
/// Yes, by default: reporting success for a touch that went somewhere
/// else is the thing this check exists to stop. `SMIX_TAP_HIT_MISMATCH
/// =warn` downgrades it, so a suite written before the check can be
/// moved over a flow at a time rather than all at once.
///
/// Deliberately not the other way round. Shipping it as a warning and
/// promising to make it fail later hands the value of the change to the
/// next release, and the release after that inherits a suite that has
/// been green through every miss.
pub(crate) fn tap_mismatch_is_fatal() -> bool {
    !std::env::var("SMIX_TAP_HIT_MISMATCH")
        .map(|v| v.eq_ignore_ascii_case("warn"))
        .unwrap_or(false)
}

/// One element, as either side describes it — not a whole `A11yNode`:
/// every extra field is another way two truthful descriptions differ.
#[derive(Clone, Debug, PartialEq)]
pub struct HitElement {
    /// Accessibility identifier, empty when the element has none.
    pub identifier: String,
    /// Accessibility label, empty when the element has none.
    pub label: String,
    /// `(x, y, w, h)` in the app's coordinate space.
    pub frame: (f64, f64, f64, f64),
    /// In a layer drawn under the one the point is in front of.
    pub behind: bool,
}

/// What a wait that never found its element says beyond the failure.
///
/// Text that is on screen and in no accessibility tree is the app keeping
/// it from accessibility, and no reader of that tree can see it. Measured
/// on iOS 27 with a consumer's toast: its fade-out was scheduled with a
/// delay the moment it appeared, which sets its alpha to 0 at once, and a
/// view at alpha 0 is not accessible while it is still on screen; and on
/// iOS 26.5 and 27, a toast added to a view that lists its own
/// `accessibilityElements`. Pixels still show both.
pub(crate) fn wait_miss_hint(selector: &Selector, tree_hit_offscreen: bool) -> Option<String> {
    if tree_hit_offscreen {
        return Some(
            "the a11y tree matched this selector but the LIVE \
             on-screen check refuted it every time — the element \
             exists with a stale/drifted snapshot frame (typically \
             below the fold on iOS 26.5 + RN Fabric). Use \
             scrollUntilVisible to bring it into the viewport \
             first, or an ocrText tier to assert by pixels."
                .to_string(),
        );
    }
    matches!(selector, Selector::Text { .. }).then(|| {
        "if this text is on screen, the app keeps it from accessibility and \
         no tree has it — a view at alpha 0 is not accessible, and \
         `UIView.animate(withDuration:delay:)` sets the end alpha the moment \
         it is scheduled, so a toast whose fade-out is scheduled on arrival \
         is at alpha 0 the whole time it shows; a view that lists its own \
         `accessibilityElements` also leaves out what is added to it later. \
         Or look for it by pixels with `ocrText:`."
            .to_string()
    })
}

// The two spaces and the stamp are wire shapes — the runner reports
// them and both the client and this crate read them, so they live in
// the crate whose job that is rather than here, where the client could
// not reach them.
pub use smix_runner_wire::{CoordinateSpace, Rect};

/// Whether a tap may proceed, given the spaces it is about to cross.
#[derive(Clone, Debug, PartialEq)]
pub enum TapSpaceVerdict {
    Proceed,
    Refuse { message: String },
}

/// Decide before touching anything.
///
/// Refusing is the whole point. A tap into a space the touch will not
/// be read in still resolves the element, still reports the aim inside
/// it, and still changes nothing — three signals that all point at the
/// caller's selector, which is where the consumer who found this spent
/// their afternoon. Invariant §9 #1 ③: a capability that is not
/// available is a loud error, never a quiet degradation.
pub fn decide_tap_outcome(space: &CoordinateSpace) -> TapSpaceVerdict {
    if space.spaces_agree {
        return TapSpaceVerdict::Proceed;
    }

    let app = space.app_frame;
    let root = space.snapshot_root_frame;
    // Say which way round each rectangle is, and what the stamp implies
    // the screen must be. Two identical numbers printed under the word
    // "different" read as agreement; the reader has to be able to see
    // that the frames match each other and the stamp is the odd one.
    let shape = |w: f64, h: f64| if w > h { "landscape" } else { "portrait" };
    let stamped_shape = match space.event_record_orientation.as_str() {
        "landscapeLeft" | "landscapeRight" => "landscape",
        _ => "portrait",
    };
    let message = format!(
        "this device's screen and the touch it would receive are described in \
         different spaces, so a tap aimed from the tree would not land where the \
         tree says it is.\n\
         \x20 the app is laid out    {aw}x{ah} ({app_shape})\n\
         \x20 the tree agrees        {rw}x{rh} ({root_shape})\n\
         \x20 the touch is stamped   {stamp} — so its coordinates are read \
         against a {stamped_shape} screen (the device reports {device})\n\
         \n\
         This is not your selector, and it is not the app: smix would have \
         reported this tap as aimed inside its target and moved nothing. \
         Refusing instead.\n\
         Portrait works. If you need this screen driven now, drive it portrait; \
         there is no coordinate you can pass that works around it, because the \
         point is recomputed after you pass it.",
        aw = app.w,
        ah = app.h,
        rw = root.w,
        rh = root.h,
        app_shape = shape(app.w, app.h),
        root_shape = shape(root.w, root.h),
        stamped_shape = stamped_shape,
        stamp = space.event_record_orientation,
        device = space.device_orientation,
    );
    TapSpaceVerdict::Refuse { message }
}

/// What an act turned out to have done.
#[derive(Clone, Debug, PartialEq)]
pub enum ActVerdict {
    /// The point aimed at was inside the element aimed at, as the
    /// accessibility snapshot describes the screen.
    ///
    /// Not "the touch arrived". The comparison is geometric and happens
    /// entirely in snapshot space; whether the synthesised event is then
    /// read in that same space is a separate question, and on a landscape
    /// screen the answer is no.
    Confirmed,
    /// The point was inside something else, or inside nothing.
    Missed(String),
    /// There was nothing to compare the touch against.
    ///
    /// A step with this verdict does NOT fail: it is what a touch aimed
    /// at a point rather than a node gets — a raw coordinate, or text
    /// found by OCR — and failing those would take away the only way to
    /// drive a screen with no accessibility nodes. The CLI prints the
    /// reason beside the result.
    ///
    /// It used to be broader, and that is how it hid a defect. Every
    /// Android selector tap came back with no chain and was given this
    /// verdict, while this comment said it was "not a pass" and the
    /// flow counted it as one: a dialog confirm pressed below the dialog
    /// was reported as `tapped`. A selector aimed at a node now gets
    /// `Confirmed` or `Missed`, and a runner that reports nothing about
    /// where a touch went fails the step (see [`landing_outcome`]).
    Unconfirmable(String),
}

impl ActVerdict {
    /// The verdict as a read-back of the touch: a miss differs, accepted
    /// only where `SMIX_TAP_HIT_MISMATCH=warn` let it through.
    pub fn read_back(&self) -> Result<(), Unverified> {
        match self {
            Self::Confirmed => Ok(()),
            Self::Missed(what) => Err(Unverified::differs_allowed_by(
                "SMIX_TAP_HIT_MISMATCH=warn",
                FailureCode::TapMissed.usual_cause(),
                ReadValue::flag(false),
                format!("the touch missed: {what}"),
            )),
            Self::Unconfirmable(why) => Err(Unverified::unread(why.clone())),
        }
    }
}

/// Wall clock in milliseconds, for anchoring a press window and the
/// captures taken alongside it to the same timeline.
#[must_use]
pub fn host_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
