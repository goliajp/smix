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
            "field-not-empty" to SessionWire.clearTextBody("set-text", 0, held(masked, "xabc"), held(masked, "xa"), 2, masked, false, null),
            "clear-text-ok" to SessionWire.clearTextBody("set-text", 0, held(masked, "xabc"), "", 1, masked, false, null),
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

    @Test
    fun a_secret_is_said_by_lengths_only() {
        val typed = "kiwi7"
        val readText = "KIWI7x"
        fun count(s: String, part: String) = s.windowed(part.length).count { it == part }
        val secret = TypedWire.Read(false, true, typed.length, "", null)
        val plain = TypedWire.Read(false, false, typed.length, "", null)
        val left = ChunkedInput.ChunkedResult.FieldLeft(readText, 0, 2, false)
        val lost = ChunkedInput.ChunkedResult.FocusLeft(readText, 0, 2, short = true)
        val unfocused = ChunkedInput.ChunkedResult.FocusLeft(readText, 0, 2, short = false)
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
}
