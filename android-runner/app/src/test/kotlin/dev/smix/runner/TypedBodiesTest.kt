// Every answer /input-text and /clear-text give about the field, by name,
// for a field that does not mask and one that does. The typed text is in no
// key; what the field read is in a key only where the host prints it, and
// never for a declared secret.
//
// Compared as JSON values: the test classpath's org.json keeps keys in a
// hash map, so the order of the text is not the device's.

package dev.smix.runner

import dev.smix.runner.TypedVerdict.Decision
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TypedBodiesTest {
    private val b = "\u2022"

    private fun read(masked: Boolean, secret: Boolean = false) =
        TypedWire.Read(masked, secret, typedLength = 3, before = if (masked) b else "x", judged = null)

    private fun held(masked: Boolean, plain: String) = if (masked) b.repeat(plain.length) else plain

    /** The seven bodies, by name, for one kind of field. */
    private fun bodies(masked: Boolean): Map<String, String> {
        val r = read(masked)
        return mapOf(
            "matched" to TypedWire.inputTextBody(r, Decision.Matched(held(masked, "xabc")), 1, 0, "type"),
            "differs-200" to TypedWire.inputTextBody(r, Decision.Differs(held(masked, "xABC")), 1, 0, "type"),
            "differs-500" to TypedWire.failureBody("text_did_not_land", "m", r, Decision.Differs(held(masked, "xab"))),
            "stopped" to TypedWire.failureBody("text_did_not_land", "m", r, Decision.Unread("still_changing", held(masked, "xab"), held(masked, "xa"))),
            "unread-field-left" to TypedWire.leftWithEverythingBody(r, held(masked, "xab"), 2),
            "field-not-empty" to SessionWire.clearTextBody("set-text", 0, held(masked, "xabc"), held(masked, "xa"), 2, masked, false, null, false),
            "clear-text-ok" to SessionWire.clearTextBody("set-text", 0, held(masked, "xabc"), "", 1, masked, false, null, false),
        )
    }

    private fun expected(masked: Boolean): Map<String, String> {
        val m = masked
        val text: (String) -> String = { if (m) "" else ""","heldText":"$it"""" }
        return mapOf(
            "matched" to """{"ok":true,"status":"ok","method":"type","chunks":1,"retyped":0,"readOutcome":"matched","masked":$m,"identifiedBy":"node","typedLength":3,"beforeLength":1,"heldLength":4}""",
            "differs-200" to """{"ok":false,"status":"text_did_not_land","error":"text_did_not_land","method":"type","chunks":1,"retyped":0,"readOutcome":"differs","masked":$m,"identifiedBy":"node","typedLength":3,"beforeLength":1,"heldLength":4${text("xABC")},"saw":"the field went from 1 to 4 character(s) for 3 typed, at two reads in a row"}""",
            "differs-500" to """{"error":"text_did_not_land","message":"m","readOutcome":"differs","masked":$m,"identifiedBy":"node","typedLength":3,"beforeLength":1,"heldLength":3${text("xab")},"saw":"the field went from 1 to 3 character(s) for 3 typed, at two reads in a row"}""",
            "stopped" to """{"error":"text_did_not_land","message":"m","readOutcome":"unread","unreadBecause":"still_changing","masked":$m,"identifiedBy":"node","typedLength":3,"beforeLength":1,"heldLength":3,"previousLength":2${if (m) "" else ""","heldText":"xab","previousText":"xa""""},"saw":"the field still changed when the bound passed: it read 2 and then 3 character(s)"}""",
            "unread-field-left" to """{"ok":true,"status":"field_left","readBack":"unread","readOutcome":"unread","unreadBecause":"field_left","masked":$m,"identifiedBy":"node","typedLength":3,"beforeLength":1,"lastReadLength":3,"chunks":2,"saw":"the field left the screen after everything was sent, holding 3 character(s) when last read"}""",
            "field-not-empty" to """{"ok":false,"status":"field_not_empty","error":"field_not_empty","method":"set-text","deletes":0,"held":2,"masked":$m,"beforeLength":4,"clears":2,"remainsLength":2${if (m) "" else ""","remainsText":"xa""""},"saw":"the field held 4 character(s) and still held 2 after 2 clear(s)"}""",
            "clear-text-ok" to """{"ok":true,"status":"ok","method":"set-text","deletes":0,"held":0,"masked":$m,"beforeLength":4,"clears":1,"readOnce":true}""",
        )
    }

    @Test
    fun every_body_by_name() {
        val got = listOf(false, true).flatMap { m -> bodies(m).map { (k, v) -> Triple(m, k, v) } }
        assertEquals(14, got.size)
        for ((m, name, body) in got) {
            val want = expected(m).getValue(name)
            val obj = JSONObject(body)
            assertTrue("$name masked=$m:\n  got  $body\n  want $want", sameJson(want, body))
            for (gone in listOf("text", "before", "lastRead", "textLength")) {
                assertEquals("$name has $gone", false, obj.has(gone))
            }
            if (name.startsWith("field-not") || name.startsWith("clear-text")) {
                assertTrue(obj.get("held") is Int)
            } else {
                assertEquals("$name has held", false, obj.has("held"))
            }
        }
    }

    /** A clear that began with its field judged `in` and lost it, verbatim. */
    @Test
    fun a_clear_that_lost_its_field_says_what_it_had_sent() {
        fun lost(method: String, deletes: Int, last: String?, clears: Int, masked: Boolean, focusLeft: Boolean) =
            SessionWire.clearTextBody(method, deletes, "abcde", last, clears, masked, false, "in", focusLeft)
        val rows = listOf(
            lost("none", 0, null, 0, false, true) to
                """{"ok":false,"status":"focus_left","method":"none","deletes":0,"clears":0,"masked":false,"beforeLength":5,"focusJudged":"in","saw":"the field no longer held the focus after 0 clear(s) and 0 delete key(s), and nothing more was sent"}""",
            lost("key-events", 16, "abc", 2, true, true) to
                """{"ok":false,"status":"focus_left","method":"key-events","deletes":16,"clears":2,"masked":true,"beforeLength":5,"focusJudged":"in","saw":"the field no longer held the focus after 2 clear(s) and 16 delete key(s), and nothing more was sent"}""",
            lost("set-text", 0, null, 1, false, false) to
                """{"ok":false,"status":"field_left","method":"set-text","deletes":0,"clears":1,"masked":false,"beforeLength":5,"focusJudged":"in","saw":"the field could not be read back with the focus in it after 1 clear(s) and 0 delete key(s)"}""",
            // the field went empty by keys and the focus went with the text
            lost("select-delete", 0, null, 1, false, false) to
                """{"ok":false,"status":"field_left","method":"select-delete","deletes":0,"clears":1,"masked":false,"beforeLength":5,"focusJudged":"in","saw":"the field could not be read back with the focus in it after 1 clear(s) and 0 delete key(s)"}""",
            lost("select-delete", 0, "abcde", 1, false, true) to
                """{"ok":false,"status":"focus_left","method":"select-delete","deletes":0,"clears":1,"masked":false,"beforeLength":5,"focusJudged":"in","saw":"the field no longer held the focus after 1 clear(s) and 0 delete key(s), and nothing more was sent"}""",
            lost("select-delete", 0, "ab", 1, false, false) to
                """{"ok":false,"status":"field_not_empty","error":"field_not_empty","method":"select-delete","deletes":0,"held":2,"clears":1,"masked":false,"beforeLength":5,"focusJudged":"in","remainsLength":2,"remainsText":"ab","saw":"the field held 5 character(s) and still held 2 after 1 clear(s)"}""",
            lost("select-delete", 0, "", 1, false, false) to
                """{"ok":true,"status":"ok","method":"select-delete","deletes":0,"held":0,"clears":1,"masked":false,"beforeLength":5,"focusJudged":"in","readOnce":true}""",
        )
        assertEquals(7, rows.size)
        for ((got, want) in rows) assertTrue("\n  got  $got\n  want $want", sameJson(want, got))
    }

    @Test
    fun typing_that_stopped_part_way_is_a_500_with_a_reading() {
        val r = TypedWire.Read(false, false, 8, "x", "in")
        val left = ChunkedInput.ChunkedResult.FieldLeft("abcd", 0, 3, false)
        val lost = ChunkedInput.ChunkedResult.FocusLeft("abcd", 1, 3, ChunkedInput.LastChunk.SHORT)
        val over = ChunkedInput.focusNow("com.app", "com.kb")
        val cases = listOf(
            Triple("field_left", 1, TypedWire.stopped(left, "abcdefgh", "email", r, "")),
            Triple("focus_left", 2, TypedWire.stopped(lost, "abcdefgh", "email", r, over)),
        )
        assertEquals(2, cases.size)
        for ((kind, sent, answer) in cases) {
            assertEquals(500, answer.status)
            val b = JSONObject(answer.body)
            assertEquals(listOf(kind, kind, "unread", "in"), listOf("error", "unreadBecause", "readOutcome", "focusJudged").map(b::getString))
            assertEquals(listOf(sent, 8, 1), listOf("chunksSent", "typedLength", "beforeLength").map(b::getInt))
            // the message quotes the text of a plain field; `saw` gives lengths
            assertTrue(b.getString("message"), b.getString("message").contains("\"abcd\""))
            assertTrue(b.getString("saw"), b.getString("saw").contains("it held 4 character(s) when last read"))
            assertEquals(false, b.getString("saw").contains("abcd"))
        }
        assertTrue(JSONObject(cases[1].third.body).getString("saw").endsWith(over))
        val secret = TypedWire.stopped(lost, "abcdefgh", "email", r.copy(secret = true), "").body
        assertEquals(false, secret.contains("abcd"))
    }

    /** Which field took the text: by its identifier, class and frame, never its text. */
    @Test
    fun an_answer_after_the_keys_names_the_field_they_went_to() {
        val field = FocusInTarget.nodeOf("com.app:id/email", "Mail", "zq-held", "android.widget.EditText", 40, 100, 340, 140, true)
        val named = """{"identifier":"email","type":"android.widget.EditText","frame":[40,100,300,40]}"""
        val r = TypedWire.Read(false, false, 3, "x", "in", field)
        val bodies = listOf(
            TypedWire.inputTextBody(r, Decision.Matched("xabc"), 1, 0, "type"),
            TypedWire.inputTextBody(r, Decision.Unread("still_changing", "xab", "xa"), 1, 0, "type"),
            TypedWire.leftWithEverythingBody(r, "xab", 1),
            TypedWire.setAnswer(r, Decision.Matched("xabc")) { "" }.body,
        )
        assertEquals(4, bodies.size)
        for (body in bodies) {
            val said = JSONObject(body).optJSONObject("focused")
            assertTrue(body, said != null && sameJson(named, said.toString()))
        }
        val unjudged = TypedWire.inputTextBody(r.copy(judged = null), Decision.Matched("xabc"), 1, 0, "type")
        assertEquals(unjudged, false, JSONObject(unjudged).has("focused"))
    }

    @Test
    fun a_secret_is_said_by_lengths_only() {
        val typed = "kiwi7"
        val readText = "KIWI7x"
        fun count(s: String, part: String) = s.windowed(part.length).count { it == part }
        val secret = TypedWire.Read(false, true, typed.length, "", null)
        val plain = TypedWire.Read(false, false, typed.length, "", null)
        val left = ChunkedInput.ChunkedResult.FieldLeft(readText, 0, 2, false)
        val lost = ChunkedInput.ChunkedResult.FocusLeft(readText, 0, 2, ChunkedInput.LastChunk.SHORT)
        val unfocused = ChunkedInput.ChunkedResult.FocusLeft(readText, 0, 2, ChunkedInput.LastChunk.UNCHECKED)
        val withSecret = listOf(
            TypedWire.inputTextBody(secret, Decision.Differs(readText), 1, 0, "type"),
            TypedWire.failureBody(
                "text_did_not_land",
                ChunkedInput.chunkMessage(typed, "email", false, true, "", readText, 0, 2, 3) { null },
                secret,
                Decision.Differs(readText),
            ),
            TypedWire.failureBody("text_did_not_land", TextEntry.setDidNotLand("email", true, "", readText, false, true), secret, Decision.Differs(readText)),
            ChunkedInput.stoppedMessage(left, typed, "email", masked = false, secret = true),
            ChunkedInput.stoppedMessage(lost, typed, "email", masked = false, secret = true),
            ChunkedInput.stoppedMessage(unfocused, typed, "email", masked = false, secret = true),
        )
        assertEquals(6, withSecret.size)
        assertEquals(List(6) { 0 }, withSecret.map { count(it, readText) })
        assertEquals(List(6) { 0 }, withSecret.map { count(it, typed) })
        val messages = listOf(
            ChunkedInput.stoppedMessage(left, typed, "email", masked = false, secret = false),
            ChunkedInput.stoppedMessage(lost, typed, "email", masked = false, secret = false),
            ChunkedInput.stoppedMessage(unfocused, typed, "email", masked = false, secret = false),
        )
        assertEquals(listOf(1, 1, 1), messages.map { count(it, "\"$typed\"") })
        val differs = JSONObject(TypedWire.inputTextBody(plain, Decision.Differs(readText), 1, 0, "type"))
        assertEquals(readText, differs.getString("heldText"))
        assertEquals(1, count(differs.toString(), readText))
    }

    @Test
    fun a_set_the_node_refused_is_answered_by_the_reads() {
        val r = read(false)
        var asked = 0
        val refused = { held: String -> asked++; TextEntry.setDidNotLand("email", false, "x", held, false, false) }
        val matched = TypedWire.setAnswer(r, Decision.Matched("xabc")) { refused("xabc") }
        val differs = TypedWire.setAnswer(r, Decision.Differs("xab")) { refused("xab") }
        val unread = TypedWire.setAnswer(r, Decision.Unread("still_changing", "xab", "xa")) { refused("xab") }
        assertEquals(listOf(200, 500, 200), listOf(matched.status, differs.status, unread.status))
        assertEquals("matched", JSONObject(matched.body).getString("readOutcome"))
        assertEquals("setText", JSONObject(matched.body).getString("method"))
        val failed = JSONObject(differs.body)
        assertEquals(listOf("text_did_not_land", "differs"), listOf(failed.getString("error"), failed.getString("readOutcome")))
        assertTrue(failed.getString("message"), failed.getString("message").contains("the node refused the action"))
        assertEquals("unread", JSONObject(unread.body).getString("readOutcome"))
        // the message is built only for the field that differs
        assertEquals(1, asked)
    }

    @Test
    fun the_answer_of_a_clear_says_where_the_field_is_now() {
        assertEquals(listOf(0.25, 0.5, 0.5, 0.125), SessionWire.clearedRect(listOf(100, 400, 300, 500), 400, 800))
        // not read: the refresh failed, or the node is gone
        assertEquals(null, SessionWire.clearedRect(null, 400, 800))
        assertEquals(null, SessionWire.clearedRect(listOf(0, 400, 0, 500), 400, 800))
        assertEquals(null, SessionWire.clearedRect(listOf(0, 400, 100, 400), 400, 800))
        fun cleared(rect: List<Double>?) =
            listOf(
                SessionWire.clearTextBody("set-text", 0, "a", "", 1, false, false, "inBox", false, rect),
                SessionWire.clearTextSpentBody(false, "set-text", 0, "no stage ran", rect),
            )
        for (body in cleared(listOf(0.25, 0.5, 0.5, 0.125))) {
            assertEquals(body, "[0.25,0.5,0.5,0.125]", JSONObject(body).getJSONArray("clearedRect").toString())
        }
        for (body in cleared(null)) assertEquals(body, false, JSONObject(body).has("clearedRect"))
    }
}
