package dev.smix.runner

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class KeyboardDismissalTest {
    /** A keyboard up in the [up] spans of a clock the looks and pauses move, and what the route did to it. */
    private class Screen(private vararg val up: LongRange) {
        var now = 0L
        var looks = 0
        var keys = 0

        fun awaitGone(budgetMs: Long) = KeyboardDismissal.awaitKeyboardGone(
            budgetMs,
            { looks += 1; now += 5; up.any { now in it } },
            { now },
            { now += it },
        )

        fun dismiss() = KeyboardDismissal.putKeyboardAway({ awaitGone(0) }) { keys += 1; awaitGone(2000) }
    }

    private fun says(outcome: KeyboardDismissal.Outcome): JSONObject {
        val ok = StaysRule.verdict(outcome.up) { "$it" }.ok
        val body = JSONObject(RunnerWire.hideKeyboardBody(ok, outcome.saw))
        return StaysRule.mark(body, StaysRule.HIDE_KEYBOARD_STAYS_MS, outcome.up)
    }

    @Test
    fun aKeyboardNotUpAtTheOneLookIsTheAnswerAndNoKeyIsPressed() {
        // one still on its way up shows 200 ms later: the answer rests on
        // one look and says so, and is not held for a second
        for (screen in listOf(Screen(), Screen(200L..Long.MAX_VALUE))) {
            val said = says(screen.dismiss())
            assertEquals(1, screen.looks)
            assertEquals(5L, screen.now)
            assertEquals(0, screen.keys)
            assertTrue("$said", said.getBoolean("ok") && said.getBoolean("readOnce"))
            assertEquals("no keyboard was up at the first look, so no key was pressed", said.getString("saw"))
        }
    }

    @Test
    fun aKeyboardThatLeftAfterTheKeyWasDismissedByIt() {
        val screen = Screen(0L..200L)
        val said = says(screen.dismiss())
        assertEquals(1, screen.keys)
        assertTrue("$said", said.getBoolean("ok") && said.getBoolean("readOnce"))
        assertEquals("dismissed by the back key", said.getString("saw"))
        // answered at the first look that read it gone
        assertTrue("${screen.now}", screen.now in 201L..260L)
    }

    @Test
    fun aKeyboardStillUpWhenTheBudgetIsSpentSaysTheKeyWasPressed() {
        val screen = Screen(0L..Long.MAX_VALUE)
        val said = says(screen.dismiss())
        assertEquals(1, screen.keys)
        assertTrue("$said", !said.getBoolean("ok") && !said.has("readOnce"))
        assertEquals("the back key was pressed and the keyboard was still up at the last look", said.getString("saw"))
        assertTrue("${screen.now}", screen.now >= 2000)
    }

    @Test
    fun noLookAfterTheKeyIsNotAKeyboardReadUp() {
        val up = Poll.Held(true, stayed = false, left = 0)
        val said = says(KeyboardDismissal.putKeyboardAway({ up }) { null })
        assertTrue("$said", !said.getBoolean("ok") && !said.has("readOnce"))
        assertTrue("$said", said.getString("saw").endsWith("ran out before the keyboard was looked at again"))
    }
}
