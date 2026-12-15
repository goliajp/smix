// What /clear-text does after one look at the field it cleared.
//
// A field that publishes to its node late reads its old text for a moment
// after a clear that took; a keyboard that restarts its input session can
// also put the text back. So the field is watched for the bound, and a
// field that still holds text half a second after the first clear is
// cleared once more. The bound is counted from when the first clear
// returned: a clear that itself took longer than the bound must still be
// looked at once.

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
     * [lastLength] is what the field held at the last look, -1 for no
     * focused field; [sinceFirstMs] is counted from the end of the first
     * clear. The first branch that holds wins.
     */
    fun decide(lastLength: Int, clearsSent: Int, sinceFirstMs: Long, boundMs: Long): Step = when {
        lastLength == 0 -> Step.Empty
        lastLength == -1 -> Step.NoField
        // no clear starts once the bound has passed
        sinceFirstMs >= boundMs -> Step.Residue
        clearsSent == 1 && sinceFirstMs >= CLEAR_AGAIN_AFTER_MS -> Step.ClearAgain
        else -> Step.LookAgain
    }

    /** What the loop ended on: the last text read (null: no field) and how many clears were sent. */
    data class Ended(val last: String?, val clears: Int)

    /**
     * Look, decide, and clear again or pause, until a decision ends it.
     * [clear] is the clear action; [look] reads the field's text, null
     * when no focused field answers. The first clear has already run and
     * returned when this is called, unless [clearsSent] is 0: a field read
     * empty before any clear is only looked at.
     */
    fun watchClear(
        clearsSent: Int,
        boundMs: Long,
        pauseMs: Long,
        look: () -> String?,
        clear: () -> Unit,
        nowMs: () -> Long = { android.os.SystemClock.elapsedRealtime() },
        pause: (Long) -> Unit = { Thread.sleep(it) },
    ): Ended {
        var clears = clearsSent
        val firstEnded = nowMs()
        var ended = false
        val last = Poll.until(
            boundMs,
            pauseMs,
            {
                val text = look()
                when (decide(text?.length ?: -1, clears, nowMs() - firstEnded, boundMs)) {
                    Step.Empty, Step.NoField, Step.Residue -> ended = true
                    Step.ClearAgain -> {
                        clear()
                        clears++
                    }
                    Step.LookAgain -> {}
                }
                text
            },
            { ended },
            nowMs,
            pause,
        )
        return Ended(last, clears)
    }

    /**
     * The whole clear: none for a field read empty before it, else [clear]
     * once and then [watchClear], whose bound starts when that clear returned.
     */
    fun clearSequence(
        alreadyEmpty: Boolean,
        boundMs: Long,
        pauseMs: Long,
        look: () -> String?,
        clear: () -> Unit,
        nowMs: () -> Long = { android.os.SystemClock.elapsedRealtime() },
        pause: (Long) -> Unit = { Thread.sleep(it) },
    ): Ended {
        if (!alreadyEmpty) clear()
        return watchClear(if (alreadyEmpty) 0 else 1, boundMs, pauseMs, look, clear, nowMs, pause)
    }
}
