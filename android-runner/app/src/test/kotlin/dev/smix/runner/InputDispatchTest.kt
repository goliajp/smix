package dev.smix.runner

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class InputDispatchTest {
    @Test
    fun noHeaderIsTheDefault() {
        assertEquals(InputDispatch.Mode.A11Y, InputDispatch.parse(null))
        assertEquals(InputDispatch.Mode.A11Y, InputDispatch.parse(""))
    }

    @Test
    fun theTwoModesAreSpelledAsTheWireFormatSpellsThem() {
        assertEquals(InputDispatch.Mode.A11Y, InputDispatch.parse("a11y"))
        assertEquals(InputDispatch.Mode.KEY_EVENTS, InputDispatch.parse("key-events"))
        assertEquals(2, InputDispatch.Mode.values().size)
    }

    @Test
    fun aValueThisRunnerDoesNotKnowIsNoModeAndTheRefusalNamesTheModes() {
        val unknown = listOf("auto", "keyevents", "key_events", "A11Y")
        unknown.forEach { assertNull(it, InputDispatch.parse(it)) }
        assertEquals(4, unknown.size)
        val said = InputDispatch.unknown("auto")
        listOf("`auto`", "`a11y`", "`key-events`").forEach { assertTrue(said, said.contains(it)) }
    }

    @Test
    fun keyEventsRefusesWhatOnlySettingCanEnter() {
        val k = InputDispatch.Mode.KEY_EVENTS
        assertNotNull(InputDispatch.refusal(k, setText = true, typable = true))
        assertNotNull(InputDispatch.refusal(k, setText = false, typable = false))
        assertNull(InputDispatch.refusal(k, setText = false, typable = true))
    }

    @Test
    fun theDefaultRefusesNothing() {
        val a = InputDispatch.Mode.A11Y
        listOf(true, false).forEach { set ->
            listOf(true, false).forEach { typable ->
                assertNull(InputDispatch.refusal(a, set, typable))
            }
        }
    }
}
