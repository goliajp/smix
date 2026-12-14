package dev.smix.runner

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class StaysRuleTest {
    /** A clock that only moves when a look or a pause says so. */
    private class Clock(var now: Long = 0) {
        fun advance(ms: Long) { now += ms }
    }

    /** What a route's looks read: as asked at 100 ms, lost at [lostAt]. */
    private fun held(staysMs: Int, lostAt: Long?): Pair<Poll.Held<String>, Long> {
        val clock = Clock()
        val look: (Long) -> String = { _ ->
            clock.advance(5)
            when {
                clock.now < 100 -> "before"
                lostAt != null && clock.now >= 100 + lostAt -> "taken back"
                else -> "asked"
            }
        }
        val held = Poll.untilItStays(3000, 50, staysMs.toLong(), look, { it == "asked" }, { clock.now }, { clock.advance(it) })
        return Pair(held, clock.now)
    }

    /** The routes that read until the state has stayed. */
    private val staying = StaysRule.ROUTES.filterValues { it > 0 }

    @Test
    fun everyRouteThatStaysFailsAStateLostAfterItWasReadAndPassesOneThatStays() {
        // no route reads until its state stays; a route that is changed to
        // adds its pair here
        assertEquals(0, staying.size)
        for ((route, stays) in staying) {
            val (lost, _) = held(stays, 200)
            val lostVerdict = StaysRule.verdict(lost) { it }
            assertFalse("$route: $lostVerdict", lostVerdict.ok)
            assertTrue("$route: $lostVerdict", lostVerdict.saw.contains("taken back"))
            val (kept, endedAt) = held(stays, null)
            val keptVerdict = StaysRule.verdict(kept) { it }
            assertTrue("$route: $keptVerdict", keptVerdict.ok)
            assertTrue("$route ended at $endedAt", endedAt - 100 >= stays)
        }
    }

    @Test
    fun aStateLostAfterItWasReadIsNotOneThatStayedAndTheVerdictSaysSo() {
        val (lost, _) = held(500, 200)
        val verdict = StaysRule.verdict(lost) { "foreground=$it" }
        assertEquals(StaysRule.Verdict(false, "foreground=taken back (read as asked and lost 1 time(s))"), verdict)
        val (kept, endedAt) = held(500, null)
        assertEquals(StaysRule.Verdict(true, "asked"), StaysRule.verdict(kept) { it })
        assertTrue("ended at $endedAt", endedAt - 100 >= 500)
        assertEquals(StaysRule.Verdict(false, "no look finished"), StaysRule.verdict<String>(null) { it })
    }

    @Test
    fun aStateReadOnceIsTheAnswerWhenTheRouteDoesNotWait() {
        val (lost, endedAt) = held(0, 200)
        assertEquals(StaysRule.Verdict(true, "asked"), StaysRule.verdict(lost) { it })
        assertTrue("ended at $endedAt", endedAt < 200)
    }

    @Test
    fun aRouteThatMadeNoLookHasLostNothing() {
        // an empty /input-text sends no chunk and reads nothing, and passed
        // before the rule; "no look finished" would fail it
        assertEquals(StaysRule.Verdict(true, "nothing was read"), StaysRule.verdictIfRead<String>(null) { it })
        val (lost, _) = held(500, 200)
        assertEquals(StaysRule.verdict(lost) { it }, StaysRule.verdictIfRead(lost) { it })
    }

    @Test
    fun aSuccessReadAtOneLookSaysReadOnce() {
        val body = StaysRule.mark(JSONObject().put("ok", true), 0, held(0, null).first)
        assertTrue(body.toString(), body.optBoolean("readOnce"))
    }

    @Test
    fun aSuccessThatHadToStayDoesNotSayReadOnce() {
        val body = StaysRule.mark(JSONObject().put("ok", true), 500, held(500, null).first)
        assertFalse(body.toString(), body.has("readOnce"))
    }

    @Test
    fun aSuccessThatReadNothingDoesNotSayReadOnce() {
        // an empty /input-text answers ok and made no look to say so
        val body = StaysRule.mark(JSONObject().put("ok", true), 0, null)
        assertFalse(body.toString(), body.has("readOnce"))
    }

    @Test
    fun aFailureNeverSaysReadOnce() {
        for (stays in listOf(0, 500)) {
            val body = StaysRule.mark(JSONObject().put("ok", false), stays, held(stays, null).first)
            assertFalse("$stays: $body", body.has("readOnce"))
        }
    }

    @Test
    fun everyRouteAnswersThroughTheRuleOnce() {
        // a route that does not call the rule passes every test above
        val dir = File("src/androidTest/kotlin/dev/smix/runner")
        // input-text sends nothing for an empty text, and judges by what it read if anything
        val files = mapOf(
            "ForegroundRoutes.kt" to "verdict",
            "KeyboardRoutes.kt" to "verdict",
            "ClearTextRoutes.kt" to "verdict",
            "InputTextRoutes.kt" to "verdictIfRead",
            "WindowRoutes.kt" to "verdict",
        )
        assertEquals(StaysRule.ROUTES.size, files.size)
        for ((name, judge) in files) {
            val text = File(dir, name).readText()
            for (call in listOf("verdict", "verdictIfRead")) {
                val n = Regex("""StaysRule\.$call\(""").findAll(text).count()
                assertEquals("$name: StaysRule.$call(", if (call == judge) 1 else 0, n)
            }
            assertEquals("$name: StaysRule.mark(", 1, Regex("""StaysRule\.mark\(""").findAll(text).count())
        }
    }

    /** The arguments of every call of [callee] in [text], split at the top level; its declaration left out. */
    private fun calls(callee: String, text: String): List<List<String>> =
        Regex("""(?<!fun )(?<![\w.])${Regex.escape(callee)}\(""").findAll(text).map { call ->
            val args = mutableListOf(StringBuilder())
            var depth = 1
            for (c in text.substring(call.range.last + 1)) {
                if (c in "([{") depth++
                if (c in ")]}") depth--
                if (depth == 0) break
                if (c == ',' && depth == 1) args.add(StringBuilder()) else args.last().append(c)
            }
            args.map { it.toString().trim() }.filter { it.isNotEmpty() }
        }.toList()

    @Test
    fun everyRouteHandsTheRuleWhatItRead() {
        // `readOnce` is claimed of a read, so a route that passes a constant claims one it may not have made
        val dir = File("src/androidTest/kotlin/dev/smix/runner")
        val sources = dir.listFiles { f -> f.name.endsWith(".kt") }!!.associate { it.name to it.readText() }
        val marks = sources.values.flatMap { calls("StaysRule.mark", it) }
        assertEquals("$marks", StaysRule.ROUTES.size, marks.size)
        val name = Regex("[a-z][A-Za-z]*")
        for (args in marks) {
            assertEquals("$args", 3, args.size)
            assertTrue("$args", name.matches(args[2]) && args[2] !in listOf("null", "true", "false"))
        }
        // the argument is named in the functions that mark, and the read is handed to those
        val keyboard = sources.getValue("KeyboardRoutes.kt")
        assertEquals(1, keyboard.split("val (up, saw) = KeyboardDismissal.putKeyboardAway(").size - 1)
        assertEquals("up", calls("StaysRule.mark", keyboard).single().last())
        // the look before the key and the looks after it ask the same of the keyboard
        val looks = calls("KeyboardDismissal.awaitKeyboardGone", keyboard)
        assertEquals(listOf("0", "clock.budget(KEYBOARD_GONE_MS)"), looks.map { it.first() })
        assertEquals(setOf("{ keyboardIsUp() }"), looks.map { it.last() }.toSet())
        val input = calls("inputTextAnswer", sources.getValue("InputTextRoutes.kt"))
        assertEquals(listOf("readHeld", "lastRead"), input.map { it.last() })
    }
}
