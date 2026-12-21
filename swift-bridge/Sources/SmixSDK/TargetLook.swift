// CODEGEN: scripts/sdk/gen-target-look.py — do not edit

/// How long an action or an expectation looks for its target when the caller names no time.
public enum TargetLook {
    public static let usualMs: Int64 = 5000
    public static let usual: Duration = .milliseconds(usualMs)

    /// The longest look a tap by id is sent with; a longer one outlasts the runner.
    public static let tapByIdBoundMaxMs: UInt64 = 484755
}
