// What /clear-text does after one look at the field it cleared.
//
// A field that publishes to its node late reads its old text for a moment
// after a clear that took; a keyboard that restarts its input session can
// also put the text back. So the field is watched for the bound, and a
// field that still holds text half a second after the first clear is
// cleared once more; at once, when the first clear went by keys and its
// Delete was read to have changed nothing. The bound is counted from when the first clear
// returned: a clear that itself took longer than the bound must still be
// looked at once. Each set and each batch of delete keys goes out only
// while the field still holds the focus: the keys go to whatever does.
//
// The first clear of a field goes by keys where it can: select all, then
// Delete. Setting the text makes a TextView's keyboard start its input
// again, and a keyboard that has just started does so late: until then it
// sends typed keys on the old session and the app drops them. A deletion
// restarts nothing.

package dev.smix.runner

object ClearLoop {
    sealed class Step {
        object Empty : Step()
        object NoField : Step()
        object Residue : Step()
        object ClearAgain : Step()
        object LookAgain : Step()
    }

    /** How long the first clear is given before it is sent again. */
    const val CLEAR_AGAIN_AFTER_MS = 500L

    /**
     * [lastLength] is what the field held at the last look, -1 for a field
     * not read back; [sinceFirstMs] is counted from the end of the first
     * clear; [atOnce] is a first clear known to have changed nothing. The
     * first branch that holds wins.
     */
    fun decide(lastLength: Int, clearsSent: Int, sinceFirstMs: Long, boundMs: Long, atOnce: Boolean = false): Step = when {
        lastLength == 0 -> Step.Empty
        lastLength == -1 -> Step.NoField
        // no clear starts once the bound has passed
        sinceFirstMs >= boundMs -> Step.Residue
        clearsSent == 1 && (atOnce || sinceFirstMs >= CLEAR_AGAIN_AFTER_MS) -> Step.ClearAgain
        else -> Step.LookAgain
    }

    /**
     * What one clear sent: by which [method], how many keys of a run of
     * delete keys, whether it stopped because the field had lost the
     * focus, and whether the field was read right after its Delete and was
     * [untouched].
     */
    data class Once(val method: String, val deletes: Int, val focusLeft: Boolean, val untouched: Boolean = false) {
        /** A clear stopped before anything went out is none. */
        val counts: Int get() = if (focusLeft && deletes == 0) 0 else 1
    }

    /**
     * A clear by keys. [windowTakesKeys] says the field's window has the
     * input focus; [selectAll] sends the shortcut and says the field then
     * reads wholly selected; [delete] sends Delete and says the field then
     * reads as before.
     */
    class Keys(val windowTakesKeys: () -> Boolean, val selectAll: () -> Boolean, val delete: () -> Boolean)

    /**
     * One clear: by [keys] when given and the whole text can be selected,
     * else [set] on the field, else up to [total] delete keys in
     * batches of [batch], while [inTime]. [holdsFocus] reads the field
     * again and is asked before the set and before every batch; [delete]
     * answers false when the route's limit stopped it. With a [total] of 0
     * a field that refuses the set is left as it is.
     */
    fun clearOnce(
        total: Int,
        batch: Int,
        holdsFocus: () -> Boolean,
        set: () -> Boolean,
        delete: (Int) -> Boolean,
        inTime: () -> Boolean,
        keys: Keys? = null,
    ): Once {
        if (!holdsFocus()) return Once("none", 0, focusLeft = true)
        if (keys != null && keys.windowTakesKeys()) {
            val whole = keys.selectAll()
            if (!holdsFocus()) return Once("none", 0, focusLeft = true)
            // a Delete goes to whatever window takes keys now
            if (whole && keys.windowTakesKeys()) {
                return Once("select-delete", 0, focusLeft = false, untouched = keys.delete())
            }
        }
        if (set() || total == 0) return Once("set-text", 0, focusLeft = false)
        var deletes = 0
        while (deletes < total && inTime()) {
            if (!holdsFocus()) return Once("key-events", deletes, focusLeft = true)
            val n = minOf(batch, total - deletes)
            if (!delete(n)) break
            deletes += n
        }
        return Once("key-events", deletes, focusLeft = false)
    }

    /** How many delete keys a clear may send, of [total]: none for a caller who asked to have the text set. */
    fun deleteKeys(setFirst: Boolean, total: Int): Int = if (setFirst) 0 else total

    /** The text of the field that was cleared: null when the focus is in no field, or in [found], another one. */
    fun <N> readBack(cleared: N, found: N?, text: (N) -> String): String? =
        if (found == null || found != cleared) null else text(found)

    /**
     * What the loop ended on: the last text read (null: the field was not
     * read back), how many clears were sent, and whether one stopped
     * because the field had lost the focus.
     */
    data class Ended(val last: String?, val clears: Int, val focusLeft: Boolean = false)

    /**
     * Look, decide, and clear again or pause, until a decision ends it.
     * [clear] is the clear action; [look] reads the field's text, null
     * when it cannot be read back. The first clear has already run and
     * returned when this is called, unless [clearsSent] is 0: a field read
     * empty before any clear is only looked at. [atOnce] is what
     * [decide] takes.
     */
    fun watchClear(
        clearsSent: Int,
        boundMs: Long,
        pauseMs: Long,
        look: () -> String?,
        clear: () -> Once,
        nowMs: () -> Long = { android.os.SystemClock.elapsedRealtime() },
        pause: (Long) -> Unit = { Thread.sleep(it) },
        atOnce: Boolean = false,
    ): Ended {
        var clears = clearsSent
        val firstEnded = nowMs()
        var ended = false
        var focusLeft = false
        val last = Poll.until(
            boundMs,
            pauseMs,
            {
                val text = look()
                when (decide(text?.length ?: -1, clears, nowMs() - firstEnded, boundMs, atOnce)) {
                    Step.Empty, Step.NoField, Step.Residue -> ended = true
                    Step.ClearAgain -> {
                        val again = clear()
                        clears += again.counts
                        focusLeft = again.focusLeft
                        ended = focusLeft
                    }
                    Step.LookAgain -> {}
                }
                text
            },
            { ended },
            nowMs,
            pause,
        )
        return Ended(last, clears, focusLeft)
    }

    /**
     * The whole clear: none for a field read empty before it, else [clear]
     * once and then [watchClear], whose bound starts when that clear
     * returned. Only the first clear is given [keys]; a second one would
     * repeat what did not empty the field. A clear that lost the focus ends it: nothing more is sent
     * and the field is not looked at.
     */
    fun clearSequence(
        alreadyEmpty: Boolean,
        boundMs: Long,
        pauseMs: Long,
        look: () -> String?,
        keys: () -> Keys?,
        clear: (Keys?) -> Once,
        nowMs: () -> Long = { android.os.SystemClock.elapsedRealtime() },
        pause: (Long) -> Unit = { Thread.sleep(it) },
    ): Ended {
        var untouched = false
        if (!alreadyEmpty) {
            val first = clear(keys())
            untouched = first.untouched
            if (first.focusLeft) return Ended(null, first.counts, focusLeft = true)
        }
        return watchClear(if (alreadyEmpty) 0 else 1, boundMs, pauseMs, look, { clear(null) }, nowMs, pause, untouched)
    }
}
