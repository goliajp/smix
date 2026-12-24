// The looking and the one click of /tap-by-id.
//
// The wait follows Poll's rule: a "not yet" ends it only when the look that
// gave it began at or after the bound, so a bound of zero is one whole look.
// The touch lookup belongs to the last look and is made once, after it.
// Nothing is pressed once the route's own limit is spent: the time left is
// read directly before the click and before the touch.

package dev.smix.runner

object TapById {
    /** How long a request that names no bound is looked for. */
    const val LOOK_BOUND_MS = 1_500L

    const val PAUSE_MS = 75L

    /** The longest a look waits for the screen to go idle before it walks the tree. */
    const val LOOK_IDLE_MS = 2_000L

    /**
     * The longest UiAutomator itself waits for the screen to go idle, once
     * in finding an object and once more in clicking it: its Configurator's
     * default, which the runner leaves as it is.
     */
    const val UIAUTOMATOR_IDLE_MS = 10_000L

    data class Request(val id: String, val lookBoundMs: Long?)

    /**
     * An accessibility node that carries the id. [spelling] is the one the
     * framework's lookup hit, null when the walk found it; [click] performs
     * the node's click action and says whether it ran, null when the node
     * has no such action yet.
     */
    class Node(val spelling: String?, val click: (() -> Boolean)?)

    data class Tapped(
        /** `a11y`, `touch` or `none`. */
        val path: String,
        val sawNode: Boolean,
        val sawActionClick: Boolean,
        /** The last spelling the framework's lookup hit. */
        val spelling: String?,
        /** From the first look's start to the end of the last lookup, without the click. */
        val lookedMs: Long,
        /** The route's limit was spent when it would have pressed, and nothing was. */
        val timeRanOut: Boolean = false,
        /** It was asked to click and said it did not: the click may have gone in all the same. */
        val clickRefused: Boolean = false,
    ) {
        val ok: Boolean get() = path != "none"
    }

    data class Answer(val status: Int, val body: String, val match: String? = null)

    /**
     * Runs [wait], which throws when the screen did not go idle in its time.
     * A screen that never does is still looked at: the wait only lets a
     * change land first.
     */
    fun idleOrNot(wait: () -> Unit) {
        try {
            wait()
        } catch (_: java.util.concurrent.TimeoutException) {
        }
    }

    /** [touchTarget] looks once and returns the gesture on what it found. */
    fun lookThenClick(
        boundMs: Long,
        clock: RouteClock,
        node: () -> Node?,
        touchTarget: () -> (() -> Unit)?,
        nowMs: () -> Long = { android.os.SystemClock.elapsedRealtime() },
        pause: (Long) -> Unit = { Thread.sleep(it) },
    ): Tapped {
        val began = nowMs()
        var lookedMs = 0L
        var sawNode = false
        var sawActionClick = false
        var spelling: String? = null
        var timeRanOut = false
        var clickRefused = false
        val clicked = clock.timed("poll") {
            Poll.until(
                boundMs,
                PAUSE_MS,
                look = {
                    val seen = node()
                    lookedMs = nowMs() - began
                    if (seen != null) sawNode = true
                    if (seen?.click != null) sawActionClick = true
                    seen?.spelling?.let { spelling = it }
                    val click = seen?.click
                    if (click != null && clock.leftMs() <= 0L) timeRanOut = true
                    val ran = !timeRanOut && click?.invoke() == true
                    if (click != null && !timeRanOut && !ran) clickRefused = true
                    timeRanOut || ran
                },
                done = { it },
                nowMs = nowMs,
                pause = pause,
            )
        }
        if (timeRanOut) {
            return Tapped("none", sawNode, sawActionClick, spelling, lookedMs, timeRanOut = true, clickRefused)
        }
        if (clicked) return Tapped("a11y", sawNode, sawActionClick, spelling, lookedMs)
        val touched = clock.timed("touch") {
            val target = touchTarget()
            lookedMs = nowMs() - began
            timeRanOut = target != null && clock.leftMs() <= 0L
            if (timeRanOut) return@timed false
            target?.invoke()
            target != null
        }
        val path = if (touched) "touch" else "none"
        return Tapped(path, sawNode, sawActionClick, spelling, lookedMs, timeRanOut, clickRefused)
    }

    /** A refused request is answered before the first look. */
    fun answerTapById(
        payload: String,
        targetPackage: String?,
        clock: (limitMs: Long) -> RouteClock,
        node: (id: String) -> Node?,
        touchTarget: (id: String) -> (() -> Unit)?,
        nowMs: () -> Long = { android.os.SystemClock.elapsedRealtime() },
        pause: (Long) -> Unit = { Thread.sleep(it) },
    ): Answer {
        val req = when (val d = TypedRequest.decoded(payload, RunnerWire::decodeTapById)) {
            is TypedRequest.Decoded.Ok -> d.req
            is TypedRequest.Decoded.BadRequest -> return Answer(d.status, d.body)
        }
        val boundMs = req.lookBoundMs ?: LOOK_BOUND_MS
        val tapped = lookThenClick(
            boundMs,
            clock(RouteLimits.tapById(boundMs)),
            { node(req.id) },
            { touchTarget(req.id) },
            nowMs,
            pause,
        )
        // "miss" is distinct from "walk": the walk answering is a
        // different fact from nothing answering at all.
        val match = if (tapped.sawNode) RunnerWire.viewIdMatchKind(tapped.spelling, req.id, targetPackage) else "miss"
        val body = RunnerWire.tapByIdBody(
            tapped.ok, req.id, tapped.path, tapped.sawNode, tapped.sawActionClick, tapped.lookedMs, tapped.timeRanOut,
            tapped.clickRefused,
        )
        return Answer(200, body, match)
    }
}
