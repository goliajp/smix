pub(super) const ROW: super::Row = super::Row {
    dir: "npm/smix-rn/src",
    extension: "ts",
    generated: "targetLook.ts",
    constant: "TARGET_LOOK_USUAL_MS",
    literal: r"\b5_?000\b",
    literals: 0,
    // the import lines name the constant too, so a default is counted by its `??`
    uses: r"\?\? TARGET_LOOK_USUAL_MS\b",
    uses_expected: 6,
    also: &[
        (r"(?m)^import .*\bTARGET_LOOK_USUAL_MS\b", 2),
        (r"\bTARGET_LOOK_USUAL_MS\b", 8),
    ],
};
