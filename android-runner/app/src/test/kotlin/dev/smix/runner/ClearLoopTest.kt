// The clear of /clear-text, driven on a stand-in field and clock: a second
// clear when the first did not take, never a third, and a bound that starts
// when the first clear returned. And what one clear may send: nothing to a
// field that has lost the focus.

package dev.smix.runner

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

private val SET = ClearLoop.Once("set-text", 0, focusLeft = false)

class ClearLoopTest {
    private class Field(var text: String?, val takesOn: Int, val clearTakesMs: Long = 0) {
        var now = 0L
        var clears = 0
        fun clear(): ClearLoop.Once {
            clears++
            now += clearTakesMs
            if (clears >= takesOn) text = ""
            return SET
        }
        fun run(alreadyEmpty: Boolean = false): ClearLoop.Ended = ClearLoop.clearSequence(
            alreadyEmpty,
            RouteLimits.CLEAR_BOUND_MAX_MS,
            100,
            { text },
            { null },
            { clear() },
            { now },
            { now += it },
        )
    }

    @Test
    fun a_clear_that_takes_the_second_time_is_sent_twice() {
        val f = Field("abc", takesOn = 2)
        val ended = f.run()
        assertEquals(2, f.clears)
        assertEquals(ClearLoop.Ended("", 2), ended)
    }

    @Test
    fun a_clear_that_never_takes_is_sent_twice_and_not_three_times() {
        val f = Field("abc", takesOn = 99)
        val ended = f.run()
        assertEquals(2, f.clears)
        assertEquals(ClearLoop.Ended("abc", 2), ended)
        val body = org.json.JSONObject(
            SessionWire.clearTextBody("set-text", 0, "abc", ended.last, ended.clears, masked = false, secret = false, judged = null, focusLeft = ended.focusLeft),
        )
        assertEquals("field_not_empty", body.getString("error"))
        assertEquals(3, body.getInt("remainsLength"))
    }

    @Test
    fun an_empty_field_is_not_cleared() {
        val f = Field("", takesOn = 1)
        assertEquals(ClearLoop.Ended("", 0), f.run(alreadyEmpty = true))
        assertEquals(0, f.clears)
    }

    @Test
    fun the_bound_starts_when_the_first_clear_returned() {
        val f = Field("abc", takesOn = 1, clearTakesMs = 2_500)
        assertEquals(ClearLoop.Ended("", 1), f.run())
        assertEquals(1, f.clears)
        // the same clear, with the field still holding text at its first look
        // is looked at again, then cleared again, not left as residue
        val slow = Field("abc", takesOn = 2, clearTakesMs = 2_500)
        assertEquals(ClearLoop.Ended("", 2), slow.run())
        // a field read empty after the bound is empty, not residue
        assertEquals(ClearLoop.Step.Empty, ClearLoop.decide(0, 1, 2_400, RouteLimits.CLEAR_BOUND_MAX_MS))
        val gone = Field("abc", takesOn = 1, clearTakesMs = 2_500)
        gone.text = null
        val ended = ClearLoop.clearSequence(false, RouteLimits.CLEAR_BOUND_MAX_MS, 100, { gone.text }, { null }, { gone.clears++; gone.now += 2_500; SET }, { gone.now }, { gone.now += it })
        assertNull(ended.last)
        assertEquals(1, ended.clears)
    }

    /** A field and everything sent to it, in order; it holds the focus for [focusedFor] reads. */
    private class Acts(val focusedFor: Int, val takesSet: Boolean, val inTime: (Int) -> Boolean = { true }) {
        val sent = mutableListOf<String>()
        var reads = 0
        fun once(): ClearLoop.Once = ClearLoop.clearOnce(
            64,
            16,
            { reads++ < focusedFor },
            { (if (takesSet) "set" else "refused").let(sent::add); takesSet },
            { n -> sent += "delete $n"; true },
            { inTime(sent.count { it.startsWith("delete") }) },
        )
    }

    @Test
    fun a_clear_sends_only_while_the_field_holds_the_focus() {
        // the focus is gone, or the node is, before anything: no set and no key
        val gone = Acts(0, takesSet = true)
        assertEquals(ClearLoop.Once("none", 0, focusLeft = true), gone.once())
        assertEquals(emptyList<String>(), gone.sent)
        // refused the set and lost the focus: no key
        val refused = Acts(1, takesSet = false)
        assertEquals(ClearLoop.Once("key-events", 0, focusLeft = true), refused.once())
        assertEquals(listOf("refused"), refused.sent)
        // lost before the second batch
        val batch = Acts(2, takesSet = false)
        assertEquals(ClearLoop.Once("key-events", 16, focusLeft = true), batch.once())
        assertEquals(listOf("refused", "delete 16"), batch.sent)
        // the positive pairs: a set, every batch, and a run stopped by its own limit
        val set = Acts(1, takesSet = true)
        assertEquals(SET, set.once())
        assertEquals(listOf("set"), set.sent)
        val all = Acts(99, takesSet = false)
        assertEquals(ClearLoop.Once("key-events", 64, focusLeft = false), all.once())
        assertEquals(5, all.sent.size)
        val late = Acts(99, takesSet = false) { it < 2 }
        assertEquals(ClearLoop.Once("key-events", 32, focusLeft = false), late.once())
        assertEquals(listOf(0, 0, 1, 1, 1, 1), listOf(gone.once(), ClearLoop.Once("key-events", 0, true), ClearLoop.Once("key-events", 16, true), SET, all.once(), late.once()).map { it.counts })
    }

    @Test
    fun a_clear_that_lost_the_focus_ends_the_route_with_what_it_had_sent() {
        fun run(acts: List<ClearLoop.Once>): Triple<ClearLoop.Ended, Int, Int> {
            var now = 0L
            var clears = 0
            var looks = 0
            val ended = ClearLoop.clearSequence(
                false, RouteLimits.CLEAR_BOUND_MAX_MS, 100,
                { looks++; "abc" },
                { null },
                { acts[clears++] },
                { now },
                { now += it },
            )
            return Triple(ended, clears, looks)
        }
        val none = ClearLoop.Once("none", 0, focusLeft = true)
        val some = ClearLoop.Once("key-events", 16, focusLeft = true)
        val (first, sentFirst, looks) = run(listOf(none))
        assertEquals(ClearLoop.Ended(null, 0, focusLeft = true), first)
        assertEquals(listOf(1, 0), listOf(sentFirst, looks))
        assertEquals(ClearLoop.Ended(null, 1, focusLeft = true), run(listOf(some)).first)
        // the second clear finds the focus gone: the first one counts, and there is no third
        val (second, sentSecond, _) = run(listOf(SET, none))
        assertEquals(ClearLoop.Ended("abc", 1, focusLeft = true), second)
        assertEquals(2, sentSecond)
        assertEquals(ClearLoop.Ended("abc", 2, focusLeft = true), run(listOf(SET, some)).first)
        // the pair: a focus that stays gives the residue
        assertEquals(ClearLoop.Ended("abc", 2), run(listOf(SET, SET)).first)
    }

    @Test
    fun only_the_field_that_was_cleared_is_read_back() {
        val read = { n: String -> "text of $n" }
        assertEquals("text of a", ClearLoop.readBack("a", "a", read))
        // another field with the focus, or none, says nothing of this one
        assertNull(ClearLoop.readBack("a", "b", read))
        assertNull(ClearLoop.readBack("a", null, read))
    }

    @Test
    fun the_route_limit_is_the_sum_of_its_named_parts() {
        assertEquals(23_000L, RouteLimits.FOCUS_SETTLE_MS + RouteLimits.CLEAR_KEYS_MS + RouteLimits.CLEAR_RUNS * RouteLimits.DELETE_KEYS_MS + RouteLimits.CLEAR_BOUND_MAX_MS)
        assertEquals(31_000L, RouteLimits.CLEAR_TEXT_MS)
        assertEquals(RouteLimits.CLEAR_TEXT_MS, RouteLimits.of("/clear-text"))
    }
}
