// CODEGEN: scripts/sdk/gen-target-look.py — do not edit

package dev.smix.sdk

import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds

/** How long an action or an expectation looks for its target when the caller names no time. */
object TargetLook {
    const val USUAL_MS: Long = 5000L
    val usual: Duration = USUAL_MS.milliseconds

    /** The longest look a tap by id is sent with; a longer one outlasts the runner. */
    const val TAP_BY_ID_BOUND_MAX_MS: Long = 484755L
    val tapByIdBoundMax: Duration = TAP_BY_ID_BOUND_MAX_MS.milliseconds
}
