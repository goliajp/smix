// Typing with `reads`: the caller says what the field will read, so no chunk
// is judged against the text typed and nothing is typed again; a focus that
// left is still seen. The repair that gives up is shown beside it, on the
// same stand-in fields.

package dev.smix.runner

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ChunkedReadsTest {
    /** A field that turns what it is given with [take], the [n]th send counted from 0; it has the focus while [focusedAt] says so. */
    private class Field(val focusedAt: (n: Int) -> Boolean = { true }, val take: (sent: String, n: Int) -> String) {
        var text = ""
        var sends = 0
        fun send(erase: Int, sent: String): ChunkedInput.Reading {
            val n = sends++
            text = text.dropLast(erase) + take(sent, n)
            return ChunkedInput.Reading(text, present = true, focused = focusedAt(n))
        }
    }

    private fun type(field: Field, text: String, reads: String?): ChunkedInput.ChunkedResult =
        ChunkedInput.typeInChunks(
            text, "", false, ChunkedInput.INPUT_CHUNK_POINTS, ChunkedInput.INPUT_CHUNK_RETYPES, { false },
            ChunkedInput.judgeFor(reads),
        ) { erase, sent, _, _ -> field.send(erase, sent) }

    private val forty = "abcdefghijklmnopqrstuvwxyzabcdefghijklmn"

    @Test
    fun a_field_that_capitalises_is_typed_once_with_reads_and_fails_without() {
        assertEquals(40, forty.codePointCount(0, forty.length))
        val upper = Field { s, _ -> s.uppercase() }
        val r = type(upper, forty, forty.uppercase())
        assertEquals(2, upper.sends)
        assertEquals(ChunkedInput.ChunkedResult.Done(forty.uppercase(), chunks = 2, retyped = 0), r)
        // the positive pair: the stand-in does rewrite, and a chunk judged against the text typed fails
        val judged = type(Field { s, _ -> s.uppercase() }, forty, null)
        assertTrue("$judged", judged is ChunkedInput.ChunkedResult.Failed && judged.chunk == 0)
    }

    private fun bothWays(drop: (String, Int) -> String) {
        val repaired = Field(take = drop)
        val r = type(repaired, forty, null)
        assertTrue("$r", r is ChunkedInput.ChunkedResult.Done && r.retyped >= 1)
        assertEquals(forty, repaired.text)

        val left = Field(take = drop)
        val withReads = type(left, forty, forty)
        assertTrue("$withReads", withReads is ChunkedInput.ChunkedResult.Done && withReads.retyped == 0)
        assertTrue(left.text.length < forty.length)
        val reading = ChunkedInput.Reading(left.text, present = true, focused = true)
        assertEquals(
            TypedVerdict.Decision.Differs(left.text),
            TypedVerdict.decide("", listOf(reading, reading), forty, false, 0, TypedVerdict.READ_BOUND_MS),
        )
    }

    @Test
    fun a_dropped_tail_is_typed_again_without_reads_and_left_with_them() {
        bothWays { s, n -> if (n == 0) s.dropLast(3) else s }
    }

    @Test
    fun a_dropped_start_is_typed_again_without_reads_and_left_with_them() {
        bothWays { s, n -> if (n == 0) s.drop(1) else s }
    }

    @Test
    fun a_focus_that_leaves_after_the_first_chunk_stops_the_typing_with_reads() {
        val seventy = forty + forty.take(30)
        assertEquals(3, ChunkedInput.inputChunks(seventy, ChunkedInput.INPUT_CHUNK_POINTS).size)
        val moved = Field(focusedAt = { n -> n == 0 }) { s, _ -> s }
        val r = type(moved, seventy, seventy)
        assertEquals(ChunkedInput.ChunkedResult.FocusLeft(seventy.take(64), chunk = 1, of = 3, ChunkedInput.LastChunk.UNCHECKED), r)
        // the third chunk is not typed
        assertEquals(2, moved.sends)
        // the route answers a focus that left with its own error
        assertTrue(ChunkedInput.stoppedMessage(r, seventy, "email", false, false).contains("no longer had focus when it was read after chunk 2 of 3 was sent"))
        // the positive pair: a focus that leaves once everything is sent stops nothing
        val last = Field(focusedAt = { n -> n < 2 }) { s, _ -> s }
        assertEquals(ChunkedInput.ChunkedResult.Done(seventy, chunks = 3, retyped = 0), type(last, seventy, seventy))
        assertEquals(3, last.sends)
    }

    @Test
    fun a_focus_that_left_is_called_short_only_when_a_chunk_was_judged_short() {
        val message = { last: ChunkedInput.LastChunk, secret: Boolean ->
            ChunkedInput.stoppedMessage(ChunkedInput.ChunkedResult.FocusLeft("abcd", 1, 3, last), "abcdefgh", "email", false, secret)
        }
        val rest = " Nothing more was typed: the rest would have gone into whatever holds focus now, which is not this field."
        val unchecked = " With reads no chunk is checked, so this does not say whether that chunk arrived whole."
        val read = "input-text: email no longer had focus when it was read after chunk 2 of 3 was sent"
        val sentences = ChunkedInput.LastChunk.entries.flatMap { last -> listOf(false, true).map { message(last, it) } }
        assertEquals(6, sentences.size)
        assertEquals(
            "input-text: email lost focus with chunk 2 of 3 short, typing \"abcdefgh\"; it held \"abcd\" when last read.$rest",
            sentences[0],
        )
        assertEquals(
            "input-text: email lost focus with chunk 2 of 3 short, typing 8 character(s); it held 4 character(s) when last read.$rest",
            sentences[1],
        )
        assertEquals("$read, typing \"abcdefgh\"; it held \"abcd\" when last read.$rest", sentences[2])
        assertEquals("$read, typing 8 character(s); it held 4 character(s) when last read.$rest", sentences[3])
        assertEquals("$read, typing \"abcdefgh\"; it held \"abcd\" when last read.$unchecked$rest", sentences[4])
        assertEquals("$read, typing 8 character(s); it held 4 character(s) when last read.$unchecked$rest", sentences[5])
        // the finding is the word: a sentence about a chunk that landed, or that nobody judged, does not call it short
        assertEquals(listOf(1, 1, 0, 0, 0, 0), sentences.map { Regex("\\bshort\\b").findAll(it).count() })
    }
}
