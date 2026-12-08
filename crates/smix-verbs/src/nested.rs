//! The mappings nested inside a step: a condition, an effect to wait for,
//! a point, an annotation. Each has one row here, read by the parser where
//! the mapping sits and by `smix migrate`.

use crate::keys::Refusal;

/// One nested mapping: the keys it reads and the keys refused by name in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nested {
    /// The row's name, as the reference lists it.
    pub name: &'static str,
    /// The keys of the step that hold a mapping of this kind.
    pub under: &'static [&'static str],
    /// The keys it reads.
    pub keys: &'static [&'static str],
    /// True when it is a selector that carries `keys` beside the selector's.
    pub selector: bool,
    /// Keys refused by name in it, each with what to write instead.
    pub refused: &'static [Refusal],
}

const fn nested(
    name: &'static str,
    under: &'static [&'static str],
    keys: &'static [&'static str],
) -> Nested {
    Nested {
        name,
        under,
        keys,
        selector: false,
        refused: &[],
    }
}

const LINE: &[&str] = &["from", "to", "color", "stroke"];

/// The keys a condition mapping (`runFlow.when`, `repeat.while`) reads.
/// maestro's `YamlCondition` has these five plus `optional`, which never
/// reaches its `Condition`, so it is refused rather than read to no effect.
pub const CONDITION_KEYS: &[&str] = &["platform", "visible", "notVisible", "true", "label"];

/// Every nested mapping the parser reads, one row each.
pub static NESTED: &[Nested] = &[
    Nested {
        name: "condition",
        under: &["when", "while"],
        keys: CONDITION_KEYS,
        selector: false,
        refused: &[(
            "optional",
            "maestro accepts `when.optional` but never applies it \
             (`YamlFluentCommand.toCondition` drops it); put `optional: true` on the `runFlow` / \
             `repeat` itself",
        )],
    },
    nested("until", &["until"], &["visible", "notVisible"]),
    Nested {
        name: "shown",
        under: &["shown"],
        keys: &["atLeast", "below"],
        selector: true,
        refused: &[],
    },
    nested(
        "anchored",
        &["anchored", "anchorRelative"],
        &["anchor", "dx", "dy"],
    ),
    nested("ocrText", &["ocrText"], &["text", "locales"]),
    nested("text", &["text", "name"], &["regex", "flags"]),
    nested(
        "xy",
        &["from", "to", "start", "end", "at", "pan"],
        &["x", "y"],
    ),
    nested("mouseDrag.by", &["by"], &["x", "y"]),
    nested(
        "expect.signal",
        &["signal"],
        &["regex", "level", "timeoutMs", "window"],
    ),
    nested("expect.signals[]", &["signals"], &["regex", "level"]),
    nested(
        "expect.window",
        &["window"],
        &["sinceRun", "sinceStep", "lastMs"],
    ),
    nested(
        "resetAppData.waitFor",
        &["waitFor"],
        &["logLinePattern", "sleepMs"],
    ),
    nested("travel.points[]", &["points"], &["latitude", "longitude"]),
    nested(
        "assertScreenshot.mask[]",
        &["mask"],
        &["x", "y", "width", "height"],
    ),
    nested(
        "annotate[]",
        &["annotate"],
        &["circle", "arrow", "line", "text", "box"],
    ),
    nested(
        "annotate.circle",
        &["circle"],
        &["at", "color", "radius", "stroke"],
    ),
    nested("annotate.arrow", &["arrow"], LINE),
    nested("annotate.line", &["line"], LINE),
    nested(
        "annotate.text",
        &["text"],
        &["at", "content", "color", "size"],
    ),
    nested(
        "annotate.box",
        &["box"],
        &["at", "width", "height", "color", "stroke"],
    ),
    nested(
        "annotate.position",
        &["at", "from", "to"],
        &["x", "y", "nx", "ny"],
    ),
];

/// Look a nested mapping's row up by its name.
pub fn nested_keys(name: &str) -> Option<&'static Nested> {
    NESTED.iter().find(|n| n.name == name)
}

/// The keys `expect:` reads, by the key that picks the form. Without any
/// of them the value is a selector, as in `assertVisible`.
pub const EXPECT_FORMS: &[(&str, &[&str])] = &[
    ("signal", &["signal", "timeoutMs", "window"]),
    ("signals", &["signals", "order", "timeoutMs", "window"]),
    ("logClean", &["logClean"]),
    ("visible", &["visible", "timeoutMs"]),
    ("notVisible", &["notVisible", "timeoutMs"]),
    ("shown", &["shown", "timeoutMs"]),
];
