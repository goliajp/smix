//! One row per verb the parser dispatches: the forms its value takes and
//! the keys of its mapping form.

use crate::keys::{Keys, Refusal, VerbKeys};

const BARE: u8 = 1;
const SCALAR: u8 = 2;
const LIST: u8 = 4;

const fn row(
    verb: &'static str,
    forms: u8,
    keys: Keys,
    refused: &'static [Refusal],
    takes: &'static str,
) -> VerbKeys {
    VerbKeys {
        verb,
        bare: forms & BARE != 0,
        scalar: forms & SCALAR != 0,
        list: forms & LIST != 0,
        keys,
        refused,
        takes,
    }
}

const fn only(verb: &'static str, forms: u8, keys: &'static [&'static str]) -> VerbKeys {
    row(verb, forms, Keys::Only(keys), &[], "")
}

const fn selector(verb: &'static str, forms: u8, own: &'static [&'static str]) -> VerbKeys {
    row(verb, forms, Keys::Selector(own), &[], "")
}

const fn nothing(verb: &'static str, takes: &'static str) -> VerbKeys {
    row(verb, BARE, Keys::None, &[], takes)
}

const WEBVIEW_EVAL: &[&str] = &["js", "assert_eq"];

/// Every verb the parser dispatches, one row each.
pub static VERB_KEYS: &[VerbKeys] = &[
    row(
        "tapOn",
        SCALAR,
        Keys::Selector(&[
            "point", "optional", "dispatch", "timeout", "repeat", "delay", "until", "within",
            "retries",
        ]),
        &[(
            "waitUntilVisible",
            "smix always waits for the target before it taps. Drop the key",
        )],
        "",
    ),
    selector("doubleTapOn", SCALAR, &["optional", "timeout"]),
    selector(
        "longPressOn",
        SCALAR,
        &["point", "duration", "captureDuring", "optional", "timeout"],
    ),
    selector(
        "repeatTap",
        0,
        &["times", "intervalMs", "holdMs", "timeout"],
    ),
    selector(
        "inputText",
        SCALAR,
        &["secret", "method", "reads", "readsSecret", "forceKeyEvents"],
    ),
    row(
        "eraseText",
        BARE | SCALAR,
        Keys::None,
        &[],
        "it takes a count of characters — `eraseText: 5` — or nothing, for 50",
    ),
    only(
        "pasteText",
        BARE | SCALAR,
        &["text", "reads", "forceKeyEvents"],
    ),
    row(
        "setClipboard",
        SCALAR,
        Keys::None,
        &[],
        "it takes the text to put on the clipboard — `setClipboard: \"hello\"`",
    ),
    selector("copyTextFrom", SCALAR, &[]),
    selector("assertVisible", SCALAR, &["optional"]),
    selector("assertNotVisible", SCALAR, &["optional"]),
    only(
        "extendedWaitUntil",
        0,
        &["visible", "notVisible", "shown", "timeout", "optional"],
    ),
    row(
        "assertTrue",
        SCALAR,
        Keys::None,
        &[],
        "it takes the expression — `assertTrue: \"${output.count} > 0\"`",
    ),
    only(
        "assertScreenshot",
        SCALAR,
        &["path", "threshold", "thresholdPercentage", "mask", "cropOn"],
    ),
    selector("assertVideoPlaying", 0, &["within"]),
    selector("assertVideoFrozen", 0, &["within"]),
    selector("rememberBounds", 0, &["as"]),
    selector("assertBoundsUnchanged", 0, &["was", "within"]),
    selector("neverVisible", 0, &["during", "optional"]),
    only(
        "stays",
        0,
        &[
            "visible",
            "notVisible",
            "shown",
            "for",
            "during",
            "optional",
            "label",
        ],
    ),
    row(
        "assertWithAI",
        SCALAR,
        Keys::None,
        &[],
        "it takes the condition in plain language — `assertCondition: \"a red error toast is \
         visible\"`",
    ),
    only("extractTextWithAI", 0, &["into", "fields"]),
    only(
        "runFlow",
        SCALAR,
        &["file", "commands", "when", "as", "env", "label", "optional"],
    ),
    row(
        "retry",
        0,
        Keys::Only(&["maxRetries", "commands"]),
        &[
            ("max", "the count of retries is written `maxRetries`"),
            (
                "file",
                "smix's retry takes its steps inline; to retry a file put `- runFlow: <file>` \
                 in `commands:`",
            ),
        ],
        "",
    ),
    only(
        "repeat",
        0,
        &["times", "while", "commands", "label", "optional"],
    ),
    only("pressKey", SCALAR, &["key", "until", "within", "retries"]),
    only("back", BARE, &["label", "optional"]),
    only(
        "launchApp",
        BARE,
        &[
            "appId",
            "clearState",
            "clearKeychain",
            "stopApp",
            "arguments",
            "permissions",
            "waitForInteractiveMs",
            "front",
        ],
    ),
    only("stopApp", BARE | SCALAR, &["appId"]),
    only("killApp", BARE | SCALAR, &["appId"]),
    only("clearState", BARE, &["appId"]),
    nothing(
        "clearKeychain",
        "it clears the whole device keychain, which has no narrower scope to name",
    ),
    only(
        "takeScreenshot",
        BARE | SCALAR,
        &["name", "path", "annotate", "cropOn", "window"],
    ),
    row(
        "startRecording",
        SCALAR,
        Keys::None,
        &[],
        "it takes the output file — `startRecording: out.mp4`",
    ),
    nothing(
        "stopRecording",
        "it ends the recording `startRecording` began, which already named the file",
    ),
    row(
        "addMedia",
        SCALAR | LIST,
        Keys::None,
        &[],
        "it takes a file path or a list of them — `addMedia: [a.png, b.mp4]`",
    ),
    nothing(
        "scroll",
        "bare it is one swipe up the screen; to scroll to an element write \
         `scroll: { element: <selector> }`, and for a direction `swipe`",
    ),
    row(
        "scrollUntilVisible",
        0,
        Keys::Only(&[
            "element",
            "direction",
            "timeout",
            "visibilityPercentage",
            "centerElement",
            "label",
            "optional",
        ]),
        &[
            (
                "speed",
                "maestro's swipe duration; smix's single swipe is a fixed gesture on both \
                 runners and has no duration to set. Drop the key",
            ),
            (
                "waitToSettleTimeoutMs",
                "maestro's wait for the screen to settle after each swipe; smix looks \
                 again after every swipe and has no settle wait to tune. Drop the key",
            ),
        ],
        "",
    ),
    row(
        "swipe",
        0,
        Keys::Only(&["direction", "over", "from", "to", "start", "end"]),
        &[(
            "duration",
            "maestro's swipe duration; smix's swipe is a fixed gesture on both runners and \
             has no duration to set — for a slow, held move write `drag`. Drop the key",
        )],
        "",
    ),
    only(
        "pinch",
        0,
        &[
            "over",
            "at",
            "from",
            "to",
            "fromSpan",
            "toSpan",
            "duration",
            "pan",
            "panDuration",
            "runUp",
        ],
    ),
    only("drag", 0, &["from", "to", "hold", "duration", "release"]),
    selector("hoverOn", SCALAR, &[]),
    nothing(
        "hoverAway",
        "the pointer leaves the app, not for a place in it; to rest it on an element write \
         `hoverOn: <selector>`",
    ),
    selector("rightClickOn", SCALAR, &[]),
    only("mouseWheel", 0, &["on", "direction", "notches", "ctrl"]),
    only("mouseDrag", 0, &["from", "to", "by"]),
    nothing(
        "hideKeyboard",
        "there is one keyboard and nothing about hiding it to choose",
    ),
    row(
        "openLink",
        SCALAR,
        Keys::Only(&["link"]),
        &[
            (
                "browser",
                "smix opens the link the way the device routes it and does not force a \
                 browser. Drop the key",
            ),
            (
                "autoVerify",
                "smix does not change Android's verified-link settings. Drop the key",
            ),
        ],
        "",
    ),
    row("sendPush", 0, crate::push::KEYS, crate::push::REFUSED, ""),
    only("setLocation", 0, &["latitude", "longitude"]),
    row(
        "travel",
        0,
        Keys::Only(&["points", "speedMps", "speed_mps"]),
        &[(
            "speed",
            "the speed is written `speedMps`, in metres a second",
        )],
        "",
    ),
    nothing(
        "clearLocation",
        "a device has one location, so there is nothing to narrow it to",
    ),
    row(
        "setPermissions",
        0,
        Keys::Open("each key is a permission's name and its value allow, deny or unset"),
        &[],
        "",
    ),
    row(
        "setOrientation",
        SCALAR,
        Keys::None,
        &[],
        "it takes the orientation — `setOrientation: landscape`",
    ),
    row(
        "setPosture",
        SCALAR,
        Keys::None,
        &[],
        "it takes the posture — `setPosture: halfOpen`",
    ),
    row(
        "setEnvironment",
        0,
        Keys::Open(
            "each key is a device setting (appearance, textSize, locale, timeZone, network) \
             and its value the word to set it to",
        ),
        &[],
        "",
    ),
    only("rotateCrown", SCALAR, &["rotations", "velocity"]),
    only("setWindowSize", SCALAR, &["width", "height"]),
    only("webview_eval", SCALAR, WEBVIEW_EVAL),
    only("webViewEval", SCALAR, WEBVIEW_EVAL),
    only("webviewEval", SCALAR, WEBVIEW_EVAL),
    only("fixture", SCALAR, &["id", "timeoutMs"]),
    row(
        "expect",
        SCALAR,
        Keys::Selector(&[
            "signal",
            "signals",
            "logClean",
            "visible",
            "notVisible",
            "shown",
            "timeoutMs",
            "window",
            "order",
            "optional",
        ]),
        &[(
            "timeout",
            "on `expect` the wait is written `timeoutMs` — \
             `expect: { visible: <selector>, timeoutMs: <ms> }`",
        )],
        "",
    ),
    only("waitForAnimationToEnd", BARE | SCALAR, &["timeout"]),
    only(
        "clearAppData",
        BARE,
        &["launchArgs", "args", "launchEnv", "env"],
    ),
    row(
        "resetAppData",
        SCALAR,
        Keys::Only(&["url", "waitFor", "timeoutMs"]),
        &[(
            "via",
            "a url scheme is the only way smix resets an app's data, so there is nothing to \
             choose. Drop the key and keep `url`",
        )],
        "",
    ),
    only("clearUserDefaults", 0, &["keys", "bundleId"]),
    nothing(
        "expectLogClean",
        "it checks the whole log of this run; to look for one line write \
         `expect: { signal: <regex> }`",
    ),
    only(
        "runScript",
        SCALAR,
        &["file", "env", "when", "label", "optional"],
    ),
    row(
        "evalScript",
        SCALAR,
        Keys::None,
        &[],
        "it takes the expression as a string — and smix has no JS runtime, so a step that \
         reaches it fails; use `assertTrue` for a boolean check",
    ),
];
