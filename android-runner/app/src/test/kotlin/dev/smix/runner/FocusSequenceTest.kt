// What a route does once the wait for the focus has ended, on stand-in
// looks and a stand-in clock: the refusal before anything is typed or
// cleared, the box rule's own word, and the bound the request gives.

package dev.smix.runner

import dev.smix.runner.FocusInTarget.Box
import dev.smix.runner.FocusInTarget.Look
import dev.smix.runner.FocusInTarget.Next
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class FocusSequenceTest {
    private val email = FocusInTarget.nodeOf("com.app:id/email", null, "MARKER", "android.widget.EditText", 10, 20, 110, 70, true)
    private val elsewhere = Look<String>(null, null, FocusInTarget.elsewhereOf(email, true))

    /** Waits [boundMs] on [looks] (the last repeats) with a clock that moves only in pauses. */
    private fun wait(boundMs: Long, looks: List<Look<String>>): Pair<FocusInTarget.Waited<String>, Int> {
        var now = 0L
        var n = 0
        val w = FocusInTarget.waitFocus(boundMs, { looks[minOf(n++, looks.size - 1)] }, { now }, { now += it })
        return w to n
    }

    @Test
    fun every_look_elsewhere_is_refused_and_the_third_look_in_goes_on() {
        val (w, _) = wait(6_000, listOf(elsewhere))
        val refused = FocusInTarget.next(w)
        assertTrue("$refused", refused is Next.Refuse)
        val body = JSONObject(TypedWire.focusNotInTargetBody("email", "android.widget.EditText", listOf(10, 20, 100, 50), true, (refused as Next.Refuse).waitedMs))
        assertEquals("focus_not_in_target", body.getString("error"))
        val (on, looks) = wait(6_000, listOf(elsewhere, elsewhere, Look("field", "in", null)))
        assertEquals(Next.GoOn("field", "in"), FocusInTarget.next(on))
        assertEquals(3, looks)
    }

    @Test
    fun no_node_and_nowhere_else_is_no_focused_field() {
        assertEquals(Next.NoFocusedField, FocusInTarget.next(wait(300, listOf(Look<String>(null, null, null))).first))
        // a request with neither tapped nor focusRect: today's rule, and no word
        val (w, _) = wait(300, listOf(Look("field", FocusInTarget.judgedWord(null, Box.NoBox), null)))
        assertEquals(Next.GoOn("field", null), FocusInTarget.next(w))
    }

    @Test
    fun the_box_rule_says_its_branch() {
        fun word(tapped: Boolean, holdsPoint: Boolean, fieldUnder: Boolean): String? {
            val (keep, box) = FocusInTarget.boxRule(true, holdsPoint) { fieldUnder }
            assertTrue(keep)
            return FocusInTarget.judgedWord(if (tapped) FocusInTarget.Seen.TappedNotSeen else null, box)
        }
        val words = listOf(word(true, true, false), word(true, false, false), word(false, true, false), word(false, false, false))
        assertEquals(listOf("inBox", "tappedNotSeen", "inBox", "boxHoldsNoField"), words)
        // another field under the box: no node at any look
        assertEquals(false to Box.OtherFieldInBox, FocusInTarget.boxRule(true, false) { true })
        assertEquals(true to Box.NoBox, FocusInTarget.boxRule(false, false) { error("asked with no box") })
    }

    @Test
    fun the_wait_keeps_to_the_bound_the_request_gives() {
        val short = wait(300, listOf(elsewhere)).first.waitedMs
        assertTrue("$short", short in 300 until 1_000)
        assertTrue(wait(6_000, listOf(elsewhere)).first.waitedMs >= 6_000)
        val message = ChunkedInput.noFocusedFieldMessage(300)
        assertEquals(1, message.windowed(5).count { it == "300ms" })
        assertEquals(0, message.windowed(6).count { it == "6000ms" })
    }

    @Test
    fun tapped_without_a_bound_is_a_bad_request_on_both_routes() {
        val sentence = "focusBoundMs is required with tapped"
        val input = """{"text":"x","tapped":{"identifier":"email"}}"""
        val clear = """{"tapped":{"identifier":"email"}}"""
        assertEquals(sentence, assertThrows(IllegalArgumentException::class.java) { RunnerWire.decodeInputText(input) }.message)
        assertEquals(sentence, assertThrows(IllegalArgumentException::class.java) { RunnerWire.decodeClearText(clear) }.message)
        for (d in listOf(TypedRequest.decoded(input, RunnerWire::decodeInputText), TypedRequest.decoded(clear, RunnerWire::decodeClearText))) {
            val bad = d as TypedRequest.Decoded.BadRequest
            assertEquals(400, bad.status)
            assertEquals("bad_request", JSONObject(bad.body).getString("error"))
            assertEquals(sentence, JSONObject(bad.body).getString("message"))
        }
    }

    @Test
    fun tapped_is_decoded_by_each_of_its_names() {
        fun t(inner: String) = RunnerWire.decodeInputText("""{"text":"x","focusBoundMs":300,"tapped":$inner}""").tapped
        val each = listOf(
            t("""{"identifier":"email"}"""),
            t("""{"label":"Email"}"""),
            t("""{"text":"Email","kind":"ignored"}"""),
        )
        assertEquals(3, each.size)
        assertEquals(
            listOf(FocusInTarget.Tapped("email", null, null), FocusInTarget.Tapped(null, "Email", null), FocusInTarget.Tapped(null, null, "Email")),
            each,
        )
        assertEquals(null, RunnerWire.decodeInputText("""{"text":"x"}""").tapped)
        assertEquals(300L, RunnerWire.decodeInputText("""{"text":"x","focusBoundMs":300}""").focusBoundMs)
        assertThrows(IllegalArgumentException::class.java) { t("{}") }
        val c = RunnerWire.decodeClearText("""{"focusBoundMs":300,"tapped":{"label":"Email"},"secret":true,"clearBoundMs":9000}""")
        assertEquals(FocusInTarget.Tapped(null, "Email", null), c.tapped)
        assertEquals(true, c.secret)
        assertEquals(RouteLimits.CLEAR_BOUND_MAX_MS, c.clearBoundMs)
        assertEquals(null, RunnerWire.decodeClearText("").tapped)
        assertThrows(IllegalArgumentException::class.java) { RunnerWire.decodeClearText("""{"focusBoundMs":300,"tapped":{}}""") }
    }

    @Test
    fun the_refusal_and_the_judged_word_on_the_wire() {
        val e = FocusInTarget.elsewhereOf(email, true)
        val body = TypedWire.focusNotInTargetBody(e.identifier, e.className, e.frame, e.tappedTakesText, 300)
        val want = (
            """{"ok":false,"error":"focus_not_in_target","focused":{"identifier":"email","type":"android.widget.EditText","frame":[10,20,100,50]},"tappedTakesText":true,"waitedMs":300,"saw":"the focus is in android.widget.EditText email at [10, 20, 100, 50], not in what was tapped, after 300ms"}"""
        )
        assertTrue(body, sameJson(want, body))
        assertEquals(0, body.windowed(6).count { it == "MARKER" })
        val words = listOf("in", "inBox", "tappedNotSeen", "boxHoldsNoField").map { w ->
            JSONObject(TypedWire.inputTextBody(TypedWire.Read(false, false, 1, "", w), TypedVerdict.Decision.Matched("a"), 1, 0, "type")).getString("focusJudged")
        }
        assertEquals(listOf("in", "inBox", "tappedNotSeen", "boxHoldsNoField"), words)
        val none = JSONObject(TypedWire.inputTextBody(TypedWire.Read(false, false, 1, "", null), TypedVerdict.Decision.Matched("a"), 1, 0, "type"))
        assertEquals(false, none.has("focusJudged"))
        assertEquals(true, none.has("readOutcome"))
        val cleared = JSONObject(SessionWire.clearTextBody("set-text", 0, "a", "", 1, false, false, "inBox"))
        assertEquals("inBox", cleared.getString("focusJudged"))
    }

    /** What a route did to the field: the stand-ins of a set, a batch of delete keys, an `input text`. */
    private class Acts {
        var setText = 0
        var deleteBatches = 0
        var sent = 0
        val counts get() = listOf(setText, deleteBatches, sent)
    }

    /** /input-text's step after the wait, with stand-in actions: a set or a send for a field, an answer otherwise. */
    private fun input(next: Next<String>, acts: Acts): String =
        AfterFocus.input(next, { "refused" }, { "noField" }) { acts.setText++; acts.sent++; "typed" }

    /** /clear-text's step after the wait: a set on a field, delete keys with none. */
    private fun clear(next: Next<String>?, acts: Acts): String =
        AfterFocus.clear(next, { "refused" }) { field -> if (field != null) acts.setText++ else acts.deleteBatches++; "cleared" }

    @Test
    fun a_refusal_sets_deletes_and_sends_nothing_on_either_route() {
        val refused = FocusInTarget.next(wait(6_000, listOf(elsewhere)).first)
        assertTrue("$refused", refused is Next.Refuse)
        val onInput = Acts()
        val onClear = Acts()
        assertEquals("refused", input(refused, onInput))
        assertEquals("refused", clear(refused, onClear))
        assertEquals(listOf(0, 0, 0), onInput.counts)
        assertEquals(listOf(0, 0, 0), onClear.counts)
        // the positive pair: the same stand-ins count what a field the focus is in gets
        val field = Next.GoOn("field", "in")
        val typed = Acts()
        val cleared = Acts()
        assertEquals("typed", input(field, typed))
        assertEquals("cleared", clear(field, cleared))
        assertEquals(listOf(1, 0, 1), typed.counts)
        assertEquals(listOf(1, 0, 0), cleared.counts)
        // no focused field: /input-text answers, /clear-text falls back to delete keys
        val none = Acts()
        assertEquals("noField", input(Next.NoFocusedField, none))
        assertEquals(listOf(0, 0, 0), none.counts)
        assertEquals("cleared", clear(Next.NoFocusedField, none))
        assertEquals("cleared", clear(null, none))
        assertEquals(listOf(0, 2, 0), none.counts)
    }

    @Test
    fun the_no_focused_field_body_is_the_whole_of_what_it_was() {
        val message = "input-text: no editable field had focus after 6000ms. `input text` types into the focused " +
            "field and there was none, so the characters would have gone nowhere while this reported success."
        val bare = AfterFocus.noFocusedFieldBody(RouteLimits.FOCUS_SETTLE_MS, emptyList(), "com.app")
        val noWindow = "$message The app under test has no window in the stack at all."
        val bareWant = JSONObject().put("error", "no_focused_field").put("message", noWindow).put("windows", org.json.JSONArray())
        assertTrue(bare, sameJson(bareWant.toString(), bare))
        val rows = listOf(WindowRules.Row(WindowRules.TYPE_APPLICATION, "com.app", 1), WindowRules.Row(WindowRules.TYPE_INPUT_METHOD, "com.kb", 2, true))
        val over = AfterFocus.noFocusedFieldBody(RouteLimits.FOCUS_SETTLE_MS, rows, "com.app")
        val want = (
            """{"error":"no_focused_field","message":"$message Above com.app, and holding the focus: com.kb (an input method).",""" +
                """"windows":[{"package":"com.app","type":1,"kind":"an app window","layer":1},{"package":"com.kb","type":2,"kind":"an input method","layer":2}]}"""
            )
        assertTrue(over, sameJson(want, over))
    }
}
