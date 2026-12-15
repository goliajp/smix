// What the field says about the text typed into it, judged on two reads.
//
// One read is an instant: a field that publishes to its node late, or an
// app that rewrites what it is given a moment after it arrives, reads one
// thing and then another. So a verdict is given only when two reads in a
// row agree; a field still changing when the bound passes is said to be
// unread, with its last two reads.

package dev.smix.runner

object TypedVerdict {
    sealed class Decision {
        object LookAgain : Decision()
        data class Matched(val held: String) : Decision()
        data class Differs(val held: String) : Decision()

        /** [held] is the last read when there was one; [previous] the read before it, for `still_changing`. */
        data class Unread(val because: String, val held: String?, val previous: String?) : Decision()
    }

    /** The default pause between reads and the default bound, as the host asks when it says nothing. */
    const val READ_INTERVAL_MS = 100L
    const val READ_BOUND_MS = 3_000L

    /** The longest pause between reads a request can ask for; with the floor of one pause, what a spent budget can still cost. */
    const val READ_INTERVAL_MAX_MS = 1_000L

    /** The pause between reads a request asks for: absent is the default; anything but a whole number from 1 to the maximum is refused. */
    fun readInterval(raw: Any?): Long {
        if (raw == null) return READ_INTERVAL_MS
        val ms = when (raw) {
            is Int -> raw.toLong()
            is Long -> raw
            else -> null
        }
        if (ms == null || ms < 1 || ms > READ_INTERVAL_MAX_MS) {
            throw IllegalArgumentException("readIntervalMs must be a whole number of milliseconds from 1 to $READ_INTERVAL_MAX_MS, not $raw")
        }
        return ms
    }

    /** What the field is judged against: the caller's `reads`, else the text typed. */
    fun want(reads: String?, text: String): String = reads ?: text

    /**
     * [readings] are the reads after the keys, oldest first; [want] is the
     * caller's `reads` or else the text typed. The first branch that holds wins.
     */
    fun decide(
        before: String,
        readings: List<ChunkedInput.Reading>,
        want: String,
        masked: Boolean,
        elapsedMs: Long,
        boundMs: Long,
    ): Decision {
        val last = readings.last()
        if (!last.present) return Decision.Unread("field_left", null, null)
        val h = last.text
        val onItsWay = onItsWay(before, h, want, masked)
        if (!last.focused && onItsWay) return Decision.Unread("focus_moved", h, null)
        val previous = readings.getOrNull(readings.size - 2)
        val twoEqual = previous != null && previous.present && previous.text == h
        if (twoEqual && FieldWire.textLanded(before, h, want, masked)) return Decision.Matched(h)
        if (twoEqual && (!onItsWay || elapsedMs >= boundMs)) return Decision.Differs(h)
        if (elapsedMs >= boundMs && previous != null) return Decision.Unread("still_changing", h, previous.text)
        return Decision.LookAgain
    }

    /**
     * Whether `h` can still become what was asked: it is `before`, or
     * `before` with a proper prefix of `want` put in at one place; a masked
     * field by length alone.
     */
    fun onItsWay(before: String, h: String, want: String, masked: Boolean): Boolean {
        val grown = h.length - before.length
        if (masked) return grown in 0 until want.length
        if (grown < 0 || grown >= want.length) return false
        return (0..before.length).any { at ->
            h.regionMatches(0, before, 0, at) &&
                h.regionMatches(at, want, 0, grown) &&
                h.regionMatches(at + grown, before, at, before.length - at)
        }
    }

    /** How long the reads after the keys go on: [readBoundMs], or what is left of the caller's budget when that is less. */
    fun readBound(readBoundMs: Long, leftMs: Long): Long = minOf(readBoundMs, leftMs)

    /**
     * Read every [intervalMs] until [done] says yes of the reads so far, or
     * [boundMs] has passed; never for less than one [intervalMs]. A field
     * that is there is never left at one read [done] did not accept: a
     * second is taken one pause later whatever the clock says, and [done]
     * is asked again.
     */
    fun gatherReadings(
        intervalMs: Long,
        boundMs: Long,
        read: () -> ChunkedInput.Reading,
        done: (List<ChunkedInput.Reading>) -> Boolean,
        nowMs: () -> Long = { android.os.SystemClock.elapsedRealtime() },
        pause: (Long) -> Unit = { Thread.sleep(it) },
    ): List<ChunkedInput.Reading> {
        val seen = mutableListOf<ChunkedInput.Reading>()
        var accepted = false
        Poll.until(
            maxOf(boundMs, intervalMs),
            intervalMs,
            { seen += read(); seen.toList() },
            { rs -> done(rs).also { accepted = it } },
            nowMs,
            pause,
        )
        if (seen.size == 1 && seen[0].present && !accepted) {
            pause(intervalMs)
            seen += read()
            done(seen.toList())
        }
        return seen
    }

    data class Judged(val decision: Decision, val readings: List<ChunkedInput.Reading>)

    /**
     * Read until [decide] gives a verdict. It always gives one once two
     * reads are in and the bound has passed, and [gatherReadings] never
     * stops at one read of a field that is there, so what is returned is
     * never `LookAgain`. The bound is never under one [intervalMs].
     */
    fun judge(
        before: String,
        want: String,
        masked: Boolean,
        intervalMs: Long,
        boundMs: Long,
        read: () -> ChunkedInput.Reading,
        nowMs: () -> Long = { android.os.SystemClock.elapsedRealtime() },
        pause: (Long) -> Unit = { Thread.sleep(it) },
    ): Judged {
        val began = nowMs()
        val bound = maxOf(boundMs, intervalMs)
        var decision: Decision = Decision.LookAgain
        val readings = gatherReadings(intervalMs, bound, read, { rs ->
            decision = decide(before, rs, want, masked, nowMs() - began, bound)
            decision != Decision.LookAgain
        }, nowMs, pause)
        return Judged(decision, readings)
    }

    /** Two reads in a row that agree: what the wait after a chunk asks when no chunk is judged. */
    fun lastTwoEqual(rs: List<ChunkedInput.Reading>): Boolean =
        rs.size >= 2 && rs[rs.size - 1] == rs[rs.size - 2] || rs.lastOrNull()?.present == false

    /**
     * What the reads after a chunk that missed say: two that agree are a
     * field that differs, a field gone is `field_left`, and reads still
     * changing at the bound are `still_changing`.
     */
    fun settled(rs: List<ChunkedInput.Reading>): Decision {
        val last = rs.last()
        if (!last.present) return Decision.Unread("field_left", null, null)
        val previous = rs.getOrNull(rs.size - 2)
        if (previous != null && previous == last) return Decision.Differs(last.text)
        return Decision.Unread("still_changing", last.text, previous?.text)
    }
}
