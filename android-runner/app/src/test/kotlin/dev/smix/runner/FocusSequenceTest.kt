// What a route does once the wait for the focus has ended, on stand-in
// looks and a stand-in clock: the refusal before anything is typed or
// cleared, the box rule's own word, and the bound the request gives.

package dev.smix.runner

import dev.smix.runner.FocusInTarget.Box
import dev.smix.runner.FocusInTarget.Look
import dev.smix.runner.FocusInTarget.Next
import dev.smix.runner.FocusInTarget.Seen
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
        val answer = AfterFocus.refusal(refused as Next.Refuse)
        // a 500 with no reading is an error whose body the host does not read
        assertEquals(200, answer.status)
        assertEquals("focus_not_in_target", JSONObject(answer.body).getString("error"))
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
            val box = FocusInTarget.boxRule(true, holdsPoint) { fieldUnder }
            return FocusInTarget.lookAt("field", email, if (tapped) Seen.TappedNotSeen else null, null) { box }.judged
        }
        val words = listOf(word(true, true, false), word(true, false, false), word(false, true, false), word(false, false, false))
        assertEquals(listOf("inBox", null, "inBox", null), words)
        assertEquals(Box.OtherFieldInBox, FocusInTarget.boxRule(true, false) { true })
        assertEquals(Box.NoBox, FocusInTarget.boxRule(false, false) { error("asked with no box") })
    }

    @Test
    fun what_each_pair_of_seen_and_box_does_next() {
        fun goesOn(word: String?) = Next.GoOn("field", word)
        fun refuses(takesText: Boolean, tappedSeen: Boolean) =
            Next.Refuse(FocusInTarget.FocusElsewhere("email", "android.widget.EditText", listOf(10, 20, 100, 50), takesText, tappedSeen), 300)
        val unseen = Seen.TappedNotSeen
        val rows = listOf(
            Triple(Seen.In, Box.NoBox, goesOn("in")),
            Triple(Seen.In, Box.InBox, goesOn("in")),
            Triple(Seen.In, Box.NoFieldInBox, goesOn("in")),
            Triple(Seen.In, Box.OtherFieldInBox, goesOn("in")),
            Triple(Seen.Elsewhere(false), Box.NoBox, refuses(false, true)),
            Triple(Seen.Elsewhere(true), Box.InBox, refuses(true, true)),
            Triple(Seen.Elsewhere(false), Box.NoFieldInBox, refuses(false, true)),
            Triple(Seen.Elsewhere(true), Box.OtherFieldInBox, refuses(true, true)),
            Triple(unseen, Box.NoBox, refuses(false, false)),
            Triple(unseen, Box.InBox, goesOn("inBox")),
            Triple(unseen, Box.NoFieldInBox, refuses(false, false)),
            Triple(unseen, Box.OtherFieldInBox, refuses(true, false)),
            Triple(null, Box.NoBox, goesOn(null)),
            Triple(null, Box.InBox, goesOn("inBox")),
            Triple(null, Box.NoFieldInBox, refuses(false, true)),
            Triple(null, Box.OtherFieldInBox, refuses(true, true)),
        )
        assertEquals(16, rows.size)
        var typed = 0
        for ((seen, box, want) in rows) {
            val look = FocusInTarget.lookAt("field", email, seen, null) { box }
            val next = FocusInTarget.next(wait(300, listOf(look)).first)
            assertEquals("$seen $box", want, next)
            val acts = Acts()
            input(next, acts)
            clear(next, acts)
            assertEquals("$seen $box", if (want is Next.GoOn<*>) listOf(2, 0, 1) else listOf(0, 0, 0), acts.counts)
            if (want is Next.GoOn<*>) typed++
        }
        assertEquals(7, typed)
        // the box is walked for only when nothing carries what was tapped
        listOf(Seen.In, Seen.Elsewhere(true)).forEach { FocusInTarget.lookAt("field", email, it, null) { error("asked for the box") } }
    }

    @Test
    fun a_box_with_no_field_under_it_is_refused_after_the_bound_without_tapped_seen() {
        val look = FocusInTarget.lookAt("field", email, null, null) { Box.NoFieldInBox }
        val (w, looks) = wait(300, listOf(look))
        assertTrue("${w.waitedMs}", w.waitedMs >= 300)
        assertTrue("$looks", looks > 1)
        val refused = FocusInTarget.next(w)
        assertTrue("$refused", refused is Next.Refuse)
        val acts = Acts()
        assertEquals("refused", input(refused, acts))
        assertEquals("refused", clear(refused, acts))
        assertEquals(listOf(0, 0, 0), acts.counts)
        val body = JSONObject(AfterFocus.refusal(refused as Next.Refuse).body)
        assertEquals("focus_not_in_target", body.getString("error"))
        assertEquals(false, body.has("tappedSeen"))
        assertEquals(false, body.getBoolean("tappedTakesText"))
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
        val body = TypedWire.focusNotInTargetBody(e, 300)
        val want = (
            """{"ok":false,"error":"focus_not_in_target","focused":{"identifier":"email","type":"android.widget.EditText","frame":[10,20,100,50]},"tappedTakesText":true,"waitedMs":300,"saw":"the focus is in android.widget.EditText email at [10, 20, 100, 50], not in what was tapped, after 300ms"}"""
        )
        assertTrue(body, sameJson(want, body))
        assertEquals(0, body.windowed(6).count { it == "MARKER" })
        val unseen = TypedWire.focusNotInTargetBody(FocusInTarget.elsewhereOf(email, false, tappedSeen = false), 300)
        val wantUnseen = (
            """{"ok":false,"error":"focus_not_in_target","focused":{"identifier":"email","type":"android.widget.EditText","frame":[10,20,100,50]},"tappedTakesText":false,"tappedSeen":false,"waitedMs":300,"saw":"the focus is in android.widget.EditText email at [10, 20, 100, 50], and no element on the screen carries what was tapped, after 300ms"}"""
        )
        assertTrue(unseen, sameJson(wantUnseen, unseen))
        val words = listOf("in", "inBox", "boxHoldsNoField").map { w ->
            JSONObject(TypedWire.inputTextBody(TypedWire.Read(false, false, 1, "", w), TypedVerdict.Decision.Matched("a"), 1, 0, "type")).getString("focusJudged")
        }
        assertEquals(listOf("in", "inBox", "boxHoldsNoField"), words)
        val none = JSONObject(TypedWire.inputTextBody(TypedWire.Read(false, false, 1, "", null), TypedVerdict.Decision.Matched("a"), 1, 0, "type"))
        assertEquals(false, none.has("focusJudged"))
        assertEquals(true, none.has("readOutcome"))
        val cleared = JSONObject(SessionWire.clearTextBody("set-text", 0, "a", "", 1, false, false, "inBox", false))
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

    /** /clear-text's step after the wait: a set on a field, an answer otherwise. */
    private fun clear(next: Next<String>?, acts: Acts): String =
        AfterFocus.clear(next, { "refused" }, { "noField" }, { "spent" }) { acts.setText++; "cleared" }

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
        // no focused field, or none looked for in time: both answer and send nothing
        val none = Acts()
        assertEquals("noField", input(Next.NoFocusedField, none))
        assertEquals(listOf(0, 0, 0), none.counts)
        assertEquals("noField", clear(Next.NoFocusedField, none))
        assertEquals("spent", clear(null, none))
        assertEquals(listOf(0, 0, 0), none.counts)
    }

    @Test
    fun a_clear_with_no_focused_field_says_nothing_was_sent_and_who_is_over_the_app() {
        val rows = listOf(WindowRules.Row(WindowRules.TYPE_APPLICATION, "com.app", 1), WindowRules.Row(WindowRules.TYPE_INPUT_METHOD, "com.kb", 2, true))
        val cases = listOf(
            AfterFocus.nothingToClear(6_000, rows, "com.app") to " Above com.app, and holding the focus: com.kb (an input method).",
            AfterFocus.nothingToClear(6_000, rows.take(1), "com.app") to "",
        )
        assertEquals(2, cases.size)
        for ((answer, over) in cases) {
            assertEquals(200, answer.status)
            val want = """{"ok":false,"status":"no_focused_field","deletes":0,"clears":0,"held":-1,"saw":"no field that takes text had the focus after 6000ms.$over"}"""
            assertTrue(answer.body, sameJson(want, answer.body))
        }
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
