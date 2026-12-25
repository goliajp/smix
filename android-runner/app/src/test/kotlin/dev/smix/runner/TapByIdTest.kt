// /tap-by-id on a clock the test moves: how often it looks, which way it
// clicks, and what the request gets back.

package dev.smix.runner

import java.util.concurrent.TimeoutException
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class TapByIdTest {
    private var now = 10_000L
    private var clock: RouteClock? = null
    private val did = mutableListOf<String>()

    /** [node] gets the number of the look, from 1; each look takes [lookMs]. */
    private fun ask(
        body: String,
        lookMs: Long = 20,
        touchable: Boolean = false,
        lookupMs: Long = 30,
        node: (Int) -> TapById.Node? = { null },
    ): TapById.Answer {
        var looks = 0
        return TapById.answerTapById(
            body,
            "dev.smix.fixture",
            clock = { limit -> RouteClock(limit) { now }.also { clock = it } },
            node = { did += "look"; now += lookMs; node(++looks) },
            touchTarget = { did += "touch-lookup"; now += lookupMs; if (touchable) ({ did += "touch" }) else null },
            nowMs = { now },
            pause = { now += it },
        )
    }

    private fun button(runs: Boolean = true) = TapById.Node("dev.smix.fixture:id/go") { did += "click"; now += 5; runs }

    private fun answered(a: TapById.Answer): JSONObject {
        assertEquals(a.body, 200, a.status)
        return JSONObject(a.body)
    }

    private val atOnce = """{"id":"go","lookBoundMs":0}"""

    @Test
    fun a_bound_of_zero_looks_once_and_clicks_by_the_action() {
        val a = ask(atOnce, touchable = true) { button() }
        assertEquals(listOf("look", "click"), did)
        val said = answered(a)
        assertEquals(listOf(true, "a11y", 20), listOf("ok", "path", "lookedMs").map(said::get))
        assertEquals("qualified", a.match)
        assertEquals("poll=25", clock!!.stagesText())
    }

    @Test
    fun an_action_that_is_ready_at_the_second_look_is_clicked_there_once() {
        val said = answered(ask("""{"id":"go"}""", touchable = true) { if (it < 2) TapById.Node(null, null) else button() })
        assertEquals(listOf("look", "look", "click"), did)
        assertEquals(listOf("a11y", 115), listOf("path", "lookedMs").map(said::get))
    }

    @Test
    fun a_view_without_the_action_is_touched_after_one_lookup() {
        val a = ask(atOnce, touchable = true) { TapById.Node(null, null) }
        assertEquals(listOf("look", "touch-lookup", "touch"), did)
        val said = answered(a)
        assertEquals(listOf(true, "touch", true, false), listOf("ok", "path", "saw_node", "saw_action_click").map(said::get))
        assertEquals("walk", a.match)
        assertEquals("poll=20 touch=30", clock!!.stagesText())
    }

    @Test
    fun nothing_there_at_zero_is_one_look_and_one_touch_lookup() {
        val a = ask(atOnce)
        assertEquals(listOf("look", "touch-lookup"), did)
        val said = answered(a)
        assertEquals(listOf(false, "none", 50), listOf("ok", "path", "lookedMs").map(said::get))
        assertEquals("miss", a.match)
    }

    @Test
    fun a_look_begun_before_the_bound_is_followed_by_one_more() {
        // the second look begins at 975 ms and ends at 1875
        answered(ask("""{"id":"go","lookBoundMs":1000}""", lookMs = 900))
        assertEquals(listOf("look", "look", "look", "touch-lookup"), did)
    }

    @Test
    fun an_action_that_did_not_run_is_asked_again_and_touched_only_after_the_last_look() {
        answered(ask("""{"id":"go","lookBoundMs":50}""", touchable = true) { button(runs = false) })
        assertEquals(listOf("look", "click", "look", "click", "touch-lookup", "touch"), did)
    }

    @Test
    fun a_node_nothing_pressed_says_whether_it_refused_the_click_or_took_none() {
        val refused = answered(ask(atOnce) { button(runs = false) })
        assertEquals(listOf(false, "press", false), listOf(refused.get("ok"), refused.get("failed"), refused.has("seen")))
        // also when the time is up after it: the click may have gone in
        val late = answered(ask(atOnce, touchable = true, lookupMs = 28_075) { button(runs = false) })
        assertEquals(listOf(false, "press", false), listOf(late.get("ok"), late.get("failed"), late.has("timeRanOut")))
        val noWay = answered(ask(atOnce) { TapById.Node(null, null) })
        assertEquals(listOf(false, "not-hittable", false), listOf(noWay.get("ok"), noWay.get("seen"), noWay.has("failed")))
        val absent = answered(ask(atOnce))
        assertEquals(listOf(false, false), listOf(absent.has("failed"), absent.has("seen")))
    }

    @Test
    fun a_screen_that_never_goes_idle_is_looked_at_all_the_same() {
        val said = answered(ask(atOnce) { TapById.idleOrNot { throw TimeoutException("not idle") }; button() })
        assertEquals(listOf("look", "click"), did)
        assertEquals("a11y", said.get("path"))
        // the pair: only the timeout is let go
        assertThrows(IllegalStateException::class.java) { TapById.idleOrNot { throw IllegalStateException("not connected") } }
    }

    @Test
    fun a_look_that_ends_past_the_limit_does_not_click_and_says_the_time_ran_out() {
        // the route's limit at a bound of zero is 28 075 ms
        val said = answered(ask(atOnce, lookMs = 28_075, touchable = true) { button() })
        assertEquals(listOf("look"), did)
        assertEquals(
            listOf(false, "none", true, "not-hittable", true),
            listOf("ok", "path", "saw_node", "seen", "timeRanOut").map(said::get),
        )
    }

    @Test
    fun a_touch_lookup_that_ends_past_the_limit_does_not_touch_and_says_the_time_ran_out() {
        val said = answered(ask(atOnce, touchable = true, lookupMs = 28_055) { TapById.Node(null, null) })
        assertEquals(listOf("look", "touch-lookup"), did)
        assertEquals(listOf(false, "none", "not-hittable", true), listOf("ok", "path", "seen", "timeRanOut").map(said::get))
    }

    @Test
    fun a_press_with_time_left_says_nothing_of_the_time() {
        val said = answered(ask(atOnce, touchable = true, lookupMs = 28_054) { TapById.Node(null, null) })
        assertEquals(listOf("look", "touch-lookup", "touch"), did)
        assertTrue(said.getBoolean("ok"))
        assertFalse(said.has("seen"))
        assertFalse(said.has("timeRanOut"))
    }

    @Test
    fun the_limit_counts_every_idle_wait_after_the_bound_and_moves_with_the_bound() {
        ask("""{"id":"go"}""") { button() }
        assertEquals(29_575L, clock!!.limitMs)
        ask("""{"id":"go","lookBoundMs":4000}""") { button() }
        assertEquals(32_075L, clock!!.limitMs)
    }

    @Test
    fun the_largest_bound_is_taken() {
        ask("""{"id":"go","lookBoundMs":2147483647}""") { button() }
        assertEquals(RouteLimits.tapById(2_147_483_647), clock!!.limitMs)
    }

    @Test
    fun a_bound_that_is_no_whole_number_of_milliseconds_is_a_400_and_nothing_is_looked_for() {
        for (raw in listOf("-1", "1.5", "true", "\"700\"", "null", "2147483648")) {
            val a = ask("""{"id":"go","lookBoundMs":$raw}""", touchable = true) { button() }
            assertEquals(raw, 400, a.status)
            val said = JSONObject(a.body)
            assertEquals("bad_request", said.getString("error"))
            assertTrue(a.body, said.getString("message").startsWith("lookBoundMs must be a whole number"))
            assertNull(a.match)
        }
        assertEquals(emptyList<String>(), did)
    }
}
