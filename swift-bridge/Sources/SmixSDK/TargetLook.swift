// CODEGEN: scripts/sdk/gen-target-look.py — do not edit

/// How long an action or an expectation looks for its target when the caller names no time.
public enum TargetLook {
    public static let usualMs: Int64 = 5000
    public static let usual: Duration = .milliseconds(usualMs)
}
