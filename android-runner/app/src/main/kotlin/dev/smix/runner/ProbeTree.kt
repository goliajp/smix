package dev.smix.runner

/// What asking an app's probe for its tree gave.
sealed interface ProbeTree {
    /// No provider answers for the app: it carries no probe.
    object NoProbe : ProbeTree

    data class Roots(val json: String) : ProbeTree

    /// The probe answered without a tree. `why` is fit to be told.
    data class Refused(val why: String) : ProbeTree

    companion object {
        /// `reason` is the probe's own words. `error` without it comes from
        /// an older probe, which could put there the message of what the
        /// app's code threw, so only that there was one is said.
        fun of(app: String, roots: String?, reason: String?, error: String?): ProbeTree = when {
            roots != null -> Roots(roots)
            reason != null -> Refused("$app's probe answered without a tree: $reason")
            error != null -> Refused("$app's probe answered with an error")
            else -> Refused("$app's probe answered without a tree")
        }
    }
}
