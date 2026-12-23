// The limit each polling route keeps to, in milliseconds.
//
// The same number as the route's `// LONGEST WAIT` statement in RunnerTest
// and as the host's table (crates/smix-runner-client/src/route_limits.rs:
// the route's own waits plus one look past each poll), which is the one the
// host waits by; runner-waits-fit-the-host holds the three equal. A route
// that keeps to it answers before the host stops waiting.

package dev.smix.runner

object RouteLimits {
    /** How long /input-text and /clear-text wait for a focused field. */
    const val FOCUS_SETTLE_MS = 6_000L

    /** What one run of /clear-text's delete keys may take; the run stops there. */
    const val DELETE_KEYS_MS = 2_500L

    /**
     * What the keys of a clear by keys may take: a down and an up of each
     * of two, and the platform holds each until the keyboard has answered
     * it or 2.5 s have passed. Only the first clear goes by keys.
     */
    const val CLEAR_KEYS_MS = 4 * 2_500L

    /** The longest read-back of /clear-text a caller's `clearBoundMs` can ask for. */
    const val CLEAR_BOUND_MAX_MS = 2_000L

    /** /clear-text clears at most twice. */
    const val CLEAR_RUNS = 2L

    /** One look past the end of a poll, as the host's table allows for each. */
    const val LOOK_MS = 4_000L

    const val CLEAR_TEXT_MS = FOCUS_SETTLE_MS + CLEAR_KEYS_MS + CLEAR_RUNS * DELETE_KEYS_MS + CLEAR_BOUND_MAX_MS + 2 * LOOK_MS

    val MS: Map<String, Long> = mapOf(
        "/back" to 11_500L,
        "/hide-keyboard" to 6_500L,
        "/set-orientation" to 14_300L,
        "/clear-text" to CLEAR_TEXT_MS,
        "/foreground" to 7_500L,
        "/window-size" to 6_000L,
        "/window-bounds" to 2_000L,
    )

    /**
     * /tap-by-id for a request that is looked for [boundMs], on a screen that
     * never goes idle: the bound, the idle wait of a look begun just before
     * it ends, one pause, the idle wait of the look begun after it, those of
     * the touch lookup and of its click, and one look past the bound.
     */
    fun tapById(boundMs: Long): Long = boundMs + TapById.LOOK_IDLE_MS + TapById.PAUSE_MS + TapById.LOOK_IDLE_MS + TapById.UIAUTOMATOR_IDLE_MS + TapById.UIAUTOMATOR_IDLE_MS + LOOK_MS

    fun of(path: String): Long =
        MS[path] ?: throw IllegalArgumentException("no route limit for $path")
}
