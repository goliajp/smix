// When a wait that polls has run out.
//
// A wait that ends on "not yet" makes a claim about its whole budget, and
// the claim rests on its latest look. Checking the clock after a look lets
// that look be one that began before the budget was over: on a loaded
// emulator one read of every window has taken two seconds, so a look
// begun early reads the old screen, finishes after the deadline, and the
// wait gives up on a state that had already changed. The budget is spent
// only once a look that began after it still says "not yet".

package dev.smix.runner

object Poll {
    /**
     * Look until [done] says yes, or until a look begun once [budgetMs]
     * had passed still says no; returns that last look either way.
     *
     * [look] receives the milliseconds left when it began (never below
     * zero), for looks that carry a wait of their own.
     */
    fun <T> until(
        budgetMs: Long,
        pauseMs: Long,
        look: (leftMs: Long) -> T,
        done: (T) -> Boolean,
        nowMs: () -> Long = { android.os.SystemClock.elapsedRealtime() },
        pause: (Long) -> Unit = { Thread.sleep(it) },
    ): T {
        val deadline = nowMs() + budgetMs
        while (true) {
            val began = nowMs()
            val seen = look(maxOf(deadline - began, 0L))
            if (done(seen) || began >= deadline) return seen
            pause(pauseMs)
        }
    }

    /** What [untilItStays] read last, and whether it stayed. */
    data class Held<T>(
        val last: T,
        /** Every look over the span read the state asked for. */
        val stayed: Boolean,
        /** How often the state asked for was read and the next look read another. */
        val left: Int,
        /** What the look before the last read; null where there was none. */
        val before: T? = null,
    )

    /**
     * Look until [asked] has held of every look for [staysMs] on end, or
     * until a look begun once [budgetMs] had passed says no.
     *
     * One look that reads the state asked for is a reading of that
     * instant: a display that turns and is turned back by the app in
     * front reads as turned once on its way. The answer is yes only when
     * looks [staysMs] apart and every look between them read it; a look
     * that reads otherwise starts the count again. A run of yes that
     * began inside the budget is followed to its end.
     */
    fun <T> untilItStays(
        budgetMs: Long,
        pauseMs: Long,
        staysMs: Long,
        look: (leftMs: Long) -> T,
        asked: (T) -> Boolean,
        nowMs: () -> Long = { android.os.SystemClock.elapsedRealtime() },
        pause: (Long) -> Unit = { Thread.sleep(it) },
    ): Held<T> {
        val deadline = nowMs() + budgetMs
        var since: Long? = null
        var left = 0
        var before: T? = null
        while (true) {
            val began = nowMs()
            val seen = look(maxOf(deadline - began, 0L))
            if (asked(seen)) {
                val from = since ?: began
                since = from
                if (began - from >= staysMs) return Held(seen, true, left, before)
            } else {
                if (since != null) left += 1
                since = null
                if (began >= deadline) return Held(seen, false, left, before)
            }
            before = seen
            pause(pauseMs)
        }
    }
}
