// The clear of /clear-text, driven on a stand-in field and clock: a second
// clear when the first did not take, never a third, and a bound that starts
// when the first clear returned.

package dev.smix.runner

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ClearLoopTest {
    private class Field(var text: String?, val takesOn: Int, val clearTakesMs: Long = 0) {
        var now = 0L
        var clears = 0
        fun clear() {
            clears++
            now += clearTakesMs
            if (clears >= takesOn) text = ""
        }
        fun run(alreadyEmpty: Boolean = false): ClearLoop.Ended = ClearLoop.clearSequence(
            alreadyEmpty,
            RouteLimits.CLEAR_BOUND_MAX_MS,
            100,
            { text },
            ::clear,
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
            SessionWire.clearTextBody("set-text", 0, "abc", ended.last, ended.clears, masked = false, secret = false, judged = null),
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
        val ended = ClearLoop.clearSequence(false, RouteLimits.CLEAR_BOUND_MAX_MS, 100, { gone.text }, { gone.clears++; gone.now += 2_500 }, { gone.now }, { gone.now += it })
        assertNull(ended.last)
        assertEquals(1, ended.clears)
    }

    @Test
    fun the_route_limit_is_the_sum_of_its_named_parts() {
        assertEquals(13_000L, RouteLimits.FOCUS_SETTLE_MS + RouteLimits.CLEAR_RUNS * RouteLimits.DELETE_KEYS_MS + RouteLimits.CLEAR_BOUND_MAX_MS)
        assertEquals(21_000L, RouteLimits.CLEAR_TEXT_MS)
        assertEquals(RouteLimits.CLEAR_TEXT_MS, RouteLimits.of("/clear-text"))
    }
}
