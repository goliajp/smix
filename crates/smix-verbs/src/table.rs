use crate::{ArgShape, VerbCategory, VerbEntry};

/// Static canonical verb table. Ordering: category-alphabetized
/// for grep-ability; each row is `(maestro, smix, category, shape)`.
pub static VERB_TABLE: &[VerbEntry] = &[
    v("tapOn", "tap", VerbCategory::Tap, ArgShape::Selector),
    v(
        "doubleTapOn",
        "doubleTap",
        VerbCategory::Tap,
        ArgShape::Selector,
    ),
    v(
        "longPressOn",
        "longPress",
        VerbCategory::Tap,
        ArgShape::Selector,
    ),
    // No maestro counterpart: maestro drives repeated taps with
    // `repeat`, which sends one request per tap. That is the thing this
    // exists to stop doing.
    v(
        "repeatTap",
        "repeatTap",
        VerbCategory::Tap,
        ArgShape::Mapping,
    ),
    v(
        "inputText",
        "fill",
        VerbCategory::Input,
        ArgShape::BareString,
    ),
    v("eraseText", "clear", VerbCategory::Input, ArgShape::Integer),
    v(
        "pasteText",
        "pasteText",
        VerbCategory::Input,
        ArgShape::None,
    ),
    v(
        "setClipboard",
        "setClipboard",
        VerbCategory::Input,
        ArgShape::BareString,
    ),
    v(
        "copyTextFrom",
        "copyTextFrom",
        VerbCategory::Input,
        ArgShape::Selector,
    ),
    v(
        "assertVisible",
        "expect",
        VerbCategory::Assert,
        ArgShape::Selector,
    ),
    v(
        "assertNotVisible",
        "expectNotVisible",
        VerbCategory::Assert,
        ArgShape::Selector,
    ),
    v(
        "extendedWaitUntil",
        "expect",
        VerbCategory::Assert,
        ArgShape::Mapping,
    ),
    v(
        "assertTrue",
        "assertTrue",
        VerbCategory::Assert,
        ArgShape::BareString,
    ),
    v(
        "assertScreenshot",
        "assertScreenshot",
        VerbCategory::Assert,
        ArgShape::Mapping,
    ),
    // smix's own: maestro has no way to ask whether a picture is moving.
    v(
        "assertVideoPlaying",
        "assertVideoPlaying",
        VerbCategory::Assert,
        ArgShape::Mapping,
    ),
    v(
        "assertVideoFrozen",
        "assertVideoFrozen",
        VerbCategory::Assert,
        ArgShape::Mapping,
    ),
    // smix's own: maestro has no way to say "nothing moved between these
    // steps", so the maestro name is the smix name.
    v(
        "rememberBounds",
        "rememberBounds",
        VerbCategory::Assert,
        ArgShape::Mapping,
    ),
    v(
        "assertBoundsUnchanged",
        "assertBoundsUnchanged",
        VerbCategory::Assert,
        ArgShape::Mapping,
    ),
    // smix's own: `assertNotVisible` asks about one instant, and a loading
    // state that flashed between two steps is gone by any instant after.
    v(
        "neverVisible",
        "neverVisible",
        VerbCategory::Assert,
        ArgShape::Mapping,
    ),
    // smix's own: a condition on one element (visible, not visible, or how
    // much of it shows) held at every reading for a span, where the
    // asserts answer about one instant.
    v("stays", "stays", VerbCategory::Assert, ArgShape::Mapping),
    // The AI-assertion tier. Opt-in and non-deterministic: a verdict comes
    // from a local `claude` CLI judging a screenshot, so these two are the
    // only verbs in the table whose result is a judgement rather than a
    // measurement.
    v(
        "assertWithAI",
        "assertCondition",
        VerbCategory::Assert,
        ArgShape::BareString,
    ),
    v(
        "extractTextWithAI",
        "extractWithAI",
        VerbCategory::Assert,
        ArgShape::Mapping,
    ),
    v(
        "runFlow",
        "runFlow",
        VerbCategory::ControlFlow,
        ArgShape::Path,
    ),
    v(
        "retry",
        "retry",
        VerbCategory::ControlFlow,
        ArgShape::Mapping,
    ),
    v(
        "repeat",
        "repeat",
        VerbCategory::ControlFlow,
        ArgShape::Mapping,
    ),
    v(
        "pressKey",
        "pressKey",
        VerbCategory::ControlFlow,
        ArgShape::BareString,
    ),
    v(
        "back",
        "pressKey",
        VerbCategory::ControlFlow,
        ArgShape::None,
    ),
    v(
        "launchApp",
        "launchApp",
        VerbCategory::Lifecycle,
        ArgShape::Mapping,
    ),
    v(
        "stopApp",
        "terminate",
        VerbCategory::Lifecycle,
        ArgShape::None,
    ),
    v(
        "killApp",
        "terminate",
        VerbCategory::Lifecycle,
        ArgShape::BareString,
    ),
    v(
        "clearState",
        "reset",
        VerbCategory::Lifecycle,
        ArgShape::None,
    ),
    v(
        "clearKeychain",
        "resetKeychain",
        VerbCategory::Lifecycle,
        ArgShape::None,
    ),
    v(
        "takeScreenshot",
        "takeScreenshot",
        VerbCategory::Media,
        ArgShape::BareString,
    ),
    v(
        "startRecording",
        "startRecording",
        VerbCategory::Media,
        ArgShape::BareString,
    ),
    v(
        "stopRecording",
        "stopRecording",
        VerbCategory::Media,
        ArgShape::None,
    ),
    v(
        "addMedia",
        "addMedia",
        VerbCategory::Media,
        ArgShape::Mapping,
    ),
    v("scroll", "scroll", VerbCategory::Gesture, ArgShape::None),
    v(
        "scrollUntilVisible",
        "scroll",
        VerbCategory::Gesture,
        ArgShape::Mapping,
    ),
    v("swipe", "swipe", VerbCategory::Gesture, ArgShape::Mapping),
    v("pinch", "pinch", VerbCategory::Gesture, ArgShape::Mapping),
    v("drag", "drag", VerbCategory::Gesture, ArgShape::Mapping),
    // smix-native: a mouse pointer, which maestro does not have.
    v(
        "hoverOn",
        "hover",
        VerbCategory::Gesture,
        ArgShape::Selector,
    ),
    v(
        "hoverAway",
        "hoverAway",
        VerbCategory::Gesture,
        ArgShape::None,
    ),
    v(
        "rightClickOn",
        "rightClickOn",
        VerbCategory::Gesture,
        ArgShape::Selector,
    ),
    v(
        "mouseWheel",
        "mouseWheel",
        VerbCategory::Gesture,
        ArgShape::Mapping,
    ),
    v(
        "mouseDrag",
        "mouseDrag",
        VerbCategory::Gesture,
        ArgShape::Mapping,
    ),
    v(
        "hideKeyboard",
        "hideKeyboard",
        VerbCategory::Gesture,
        ArgShape::None,
    ),
    v(
        "openLink",
        "openUrl",
        VerbCategory::Device,
        ArgShape::BareString,
    ),
    v(
        "sendPush",
        "sendPush",
        VerbCategory::Device,
        ArgShape::Mapping,
    ),
    v(
        "setLocation",
        "setLocation",
        VerbCategory::Device,
        ArgShape::Mapping,
    ),
    v("travel", "travel", VerbCategory::Device, ArgShape::Mapping),
    v(
        "clearLocation",
        "clearLocation",
        VerbCategory::Device,
        ArgShape::None,
    ),
    v(
        "setPermissions",
        "setPermissions",
        VerbCategory::Device,
        ArgShape::Mapping,
    ),
    v(
        "setOrientation",
        "setOrientation",
        VerbCategory::Device,
        ArgShape::BareString,
    ),
    // smix's own: maestro has no hinge to drive.
    v(
        "setPosture",
        "setPosture",
        VerbCategory::Device,
        ArgShape::BareString,
    ),
    // smix's own: maestro sets no appearance, text size, language, time
    // zone or network, and puts nothing back.
    v(
        "setEnvironment",
        "setEnvironment",
        VerbCategory::Device,
        ArgShape::Mapping,
    ),
    // smix's own: maestro drives no watch or headset.
    v(
        "rotateCrown",
        "rotateCrown",
        VerbCategory::Device,
        ArgShape::Mapping,
    ),
    // smix's own: maestro has no desktop window to resize.
    v(
        "setWindowSize",
        "setWindowSize",
        VerbCategory::Device,
        ArgShape::Mapping,
    ),
    v(
        "webview_eval",
        "webviewEval",
        VerbCategory::SmixNative,
        ArgShape::BareString,
    ),
    // The spelling three of four guides use — WebView camelized as one
    // word. Same canonical name; the parser accepts all three.
    v(
        "webViewEval",
        "webviewEval",
        VerbCategory::SmixNative,
        ArgShape::BareString,
    ),
    v(
        "webviewEval",
        "webviewEval",
        VerbCategory::SmixNative,
        ArgShape::BareString,
    ),
    v(
        "fixture",
        "fixture",
        VerbCategory::SmixNative,
        ArgShape::Mapping,
    ),
    v(
        "expect",
        "expect",
        VerbCategory::SmixNative,
        ArgShape::Mapping,
    ),
    v(
        "waitForAnimationToEnd",
        "waitForAnimationToEnd",
        VerbCategory::Utility,
        ArgShape::None,
    ),
    // were absent from the table. VERB_TABLE is the enforced single
    // source of truth (a parser-dispatch ⊆ VERB_TABLE test guards it);
    // these have Step:: variants + parser dispatch but no entry until now.
    v(
        "clearAppData",
        "clearAppData",
        VerbCategory::Lifecycle,
        ArgShape::Mapping,
    ),
    v(
        "resetAppData",
        "resetAppData",
        VerbCategory::Lifecycle,
        ArgShape::Mapping,
    ),
    v(
        "clearUserDefaults",
        "clearUserDefaults",
        VerbCategory::Lifecycle,
        ArgShape::Mapping,
    ),
    v(
        "expectLogClean",
        "expectLogClean",
        VerbCategory::Assert,
        ArgShape::None,
    ),
    // Note: `evalScript` / `runScript` deliberately NOT in the table —
    // they're valid maestro verbs but flagged as unknown by migrate to
    // warn corpus maintainers that porting requires manual review
    // (typical case: script bodies contain maestro-specific APIs).
    // Consumers who want them silently preserved can add rows locally.
];

const fn v(
    maestro_name: &'static str,
    smix_name: &'static str,
    category: VerbCategory,
    arg_shape: ArgShape,
) -> VerbEntry {
    VerbEntry {
        maestro_name,
        smix_name,
        category,
        arg_shape,
    }
}
