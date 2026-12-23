// The first clear of a field by keys: which fields it is for, what has to
// be read before a Delete goes out, and what follows a Delete that did
// nothing. Driven on a stand-in field.

package dev.smix.runner

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

private val BY_KEYS = ClearLoop.Once("select-delete", 0, focusLeft = false)
private val BY_SET = ClearLoop.Once("set-text", 0, focusLeft = false)

class ClearByKeysTest {
    @Test
    fun a_whole_selection_is_measured_by_the_text_the_field_holds() {
        fun whole(text: String?, start: Int, end: Int, hint: Boolean = false) = SelectedText.of(text, hint, start, end).whole
        assertTrue(whole("abcd", 0, 4))
        assertTrue(whole("abcd", 4, 0))
        val not = listOf(
            whole("abcd", 0, 3), whole("abcd", 1, 4), whole("abcd", 4, 4), whole("abcd", 0, 0),
            whole("abcd", -1, -1), whole("", 0, 0), whole(null, 0, 0), whole(null, -1, -1),
            // a hint is no text: nothing is selected in an empty field
            whole("Search", 0, 6, hint = true),
        )
        assertEquals(List(9) { false }, not)
    }

    @Test
    fun a_compose_field_and_one_whose_extra_data_was_not_read_are_not_cleared_by_keys() {
        val framework = listOf("android.view.accessibility.extra.DATA_TEXT_CHARACTER_LOCATION_KEY")
        assertTrue(SelectedText.byKeys(false, 34, framework))
        assertTrue(SelectedText.byKeys(false, 34, emptyList()))
        assertFalse(SelectedText.byKeys(false, 34, framework + "androidx.compose.ui.semantics.id"))
        assertFalse(SelectedText.byKeys(false, 34, null))
        // before Android 14 the window list may be an old one
        assertEquals(listOf(false, true), listOf(33, 34).map { SelectedText.byKeys(false, it, framework) })
        // nor one the caller asks to have set
        assertFalse(SelectedText.byKeys(true, 34, framework))
        assertEquals(listOf(true, false), listOf("""{"setFirst":true}""", "{}").map { RunnerWire.decodeClearText(it).setFirst })
    }

    @Test
    fun a_delete_did_nothing_only_where_the_same_text_is_still_wholly_selected() {
        val before = SelectedText.Shown("abc", 0, 3)
        assertTrue(SelectedText.untouched(before, SelectedText.Shown("abc", 0, 3)))
        assertTrue(SelectedText.untouched(before, SelectedText.Shown("abc", 3, 0)))
        val changed = listOf(
            SelectedText.untouched(before, SelectedText.Shown("", 0, 0)),
            SelectedText.untouched(before, SelectedText.Shown("abc", 3, 3)),
            SelectedText.untouched(before, SelectedText.Shown("xyz", 0, 3)),
            SelectedText.untouched(before, null),
            SelectedText.untouched(null, SelectedText.Shown("abc", 0, 3)),
        )
        assertEquals(List(5) { false }, changed)
    }

    /** One clear, in the order it asks and sends; [focus] and [window] answer in turn, the last answer for good. */
    private class Acts(
        val focus: List<Boolean> = listOf(true),
        val window: List<Boolean> = listOf(true),
        val whole: Boolean = true,
        val untouched: Boolean = false,
        val takesSet: Boolean = true,
        val total: Int = 64,
    ) {
        val log = mutableListOf<String>()
        private var focusAsked = 0
        private var windowAsked = 0
        fun once(byKeys: Boolean = true): ClearLoop.Once = ClearLoop.clearOnce(
            total,
            16,
            { log += "focus?"; focus.getOrElse(focusAsked++) { focus.last() } },
            { log += "set"; takesSet },
            { log += "delete keys"; true },
            { true },
            if (!byKeys) {
                null
            } else {
                ClearLoop.Keys(
                    { log += "window?"; window.getOrElse(windowAsked++) { window.last() } },
                    { log += "select"; whole },
                    { log += "delete"; untouched },
                )
            },
        )
    }

    @Test
    fun the_window_is_asked_directly_before_the_delete_and_no_set_follows() {
        val a = Acts()
        assertEquals(BY_KEYS, a.once())
        assertEquals(listOf("focus?", "window?", "select", "focus?", "window?", "delete"), a.log)
    }

    @Test
    fun a_window_without_the_input_focus_gets_no_key() {
        // never had it: the field is set as before
        val never = Acts(window = listOf(false))
        assertEquals(BY_SET, never.once())
        assertEquals(listOf("focus?", "window?", "set"), never.log)
        // lost it to another window after the selection: no Delete goes there
        val lost = Acts(window = listOf(true, false))
        assertEquals(BY_SET, lost.once())
        assertEquals(listOf("focus?", "window?", "select", "focus?", "window?", "set"), lost.log)
    }

    @Test
    fun a_selection_that_is_not_whole_gets_the_set_and_no_delete() {
        val a = Acts(whole = false)
        assertEquals(BY_SET, a.once())
        assertEquals(0, a.log.count { it == "delete" })
        assertEquals("set", a.log.last())
    }

    @Test
    fun a_field_that_lost_the_focus_after_the_selection_gets_nothing_more() {
        val a = Acts(focus = listOf(true, false))
        assertEquals(ClearLoop.Once("none", 0, focusLeft = true), a.once())
        assertEquals("focus?", a.log.last())
        assertEquals(1, a.log.count { it == "select" })
    }

    @Test
    fun a_clear_without_keys_is_the_set() {
        val a = Acts()
        assertEquals(BY_SET, a.once(byKeys = false))
        assertEquals(listOf("focus?", "set"), a.log)
    }

    @Test
    fun a_refused_set_that_was_asked_for_is_followed_by_no_key() {
        val a = Acts(takesSet = false, total = ClearLoop.deleteKeys(setFirst = true, total = 64))
        assertEquals(BY_SET, a.once(byKeys = false))
        assertEquals(listOf("focus?", "set"), a.log)
        // the same field, for a caller who did not ask: delete keys
        val b = Acts(takesSet = false, total = ClearLoop.deleteKeys(setFirst = false, total = 64))
        assertEquals(ClearLoop.Once("key-events", 64, focusLeft = false), b.once(byKeys = false))
        assertEquals(4, b.log.count { it == "delete keys" })
        // and the whole clear of it: set twice, the text left
        var now = 0L
        val c = Acts(takesSet = false, total = ClearLoop.deleteKeys(setFirst = true, total = 64))
        val ended = ClearLoop.clearSequence(
            false, RouteLimits.CLEAR_BOUND_MAX_MS, 100, { "abc" }, { null }, { c.once(byKeys = false) }, { now }, { now += it },
        )
        assertEquals(ClearLoop.Ended("abc", 2), ended)
        assertEquals(listOf("focus?", "set", "focus?", "set"), c.log)
    }

    private val someKeys = ClearLoop.Keys({ true }, { true }, { true })

    /** A field cleared by keys first and by a set after: each clear and when it was sent. */
    private fun run(untouched: Boolean, reads: (clears: Int) -> String): Pair<ClearLoop.Ended, List<Pair<String, Long>>> {
        var now = 0L
        val sent = mutableListOf<Pair<String, Long>>()
        val ended = ClearLoop.clearSequence(
            false,
            RouteLimits.CLEAR_BOUND_MAX_MS,
            100,
            { reads(sent.size) },
            { someKeys },
            { keys ->
                val once = if (keys != null) BY_KEYS.copy(untouched = untouched) else BY_SET
                sent += once.method to now
                once
            },
            { now },
            { now += it },
        )
        return ended to sent
    }

    @Test
    fun a_delete_that_did_nothing_is_followed_by_the_set_at_once() {
        val (ended, sent) = run(untouched = true) { if (it < 2) "abc" else "" }
        assertEquals(listOf("select-delete" to 0L, "set-text" to 0L), sent)
        assertEquals(ClearLoop.Ended("", 2), ended)
        // no third clear for a field that keeps its text
        val (kept, twice) = run(untouched = true) { "abc" }
        assertEquals(2, twice.size)
        assertEquals(ClearLoop.Ended("abc", 2), kept)
        // read empty before the set: a Delete that landed late is no reason for one
        val (late, once) = run(untouched = true) { "" }
        assertEquals(1, once.size)
        assertEquals(ClearLoop.Ended("", 1), late)
    }

    @Test
    fun text_left_after_a_delete_that_did_something_waits_as_after_any_clear() {
        val (ended, sent) = run(untouched = false) { if (it < 2) "ab" else "" }
        assertEquals(listOf("select-delete" to 0L, "set-text" to ClearLoop.CLEAR_AGAIN_AFTER_MS), sent)
        assertEquals(ClearLoop.Ended("", 2), ended)
    }
}
