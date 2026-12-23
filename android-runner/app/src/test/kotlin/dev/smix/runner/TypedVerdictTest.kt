// The verdict on the field after the keys: given only at two reads in a
// row that agree, and at the bound for a field still on its way.

package dev.smix.runner

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TypedVerdictTest {
    private fun r(text: String, present: Boolean = true, focused: Boolean = true) =
        ChunkedInput.Reading(text, present, focused)

    /** Feeds [reads] one per look, 100 ms apart, until a verdict; the verdict and how many were read. */
    private fun run(reads: List<ChunkedInput.Reading>, want: String = "ada", before: String = ""): Pair<TypedVerdict.Decision, Int> {
        var i = 0
        var now = 0L
        val judged = TypedVerdict.judge(
            before, want, false, 100, 3_000,
            { reads[minOf(i++, reads.size - 1)] },
            { now },
            { now += it },
        )
        return judged.decision to judged.readings.size
    }

    @Test
    fun seven_cases() {
        val cases = listOf(
            run(listOf(r("ada"), r("ada"))),
            TypedVerdict.decide("", listOf(r("ada")), "ada", false, 0, 3_000) to 1,
            run(listOf(r("xyz"), r("xyz"))),
            run((0..40).map { r("x$it") }),
            run(listOf(r("", present = false))),
            run(listOf(r("ada"), r("adaX"), r("adaX"))),
            run(List(40) { r("ad") }),
        )
        assertEquals(7, cases.size)
        assertEquals(TypedVerdict.Decision.Matched("ada") to 2, cases[0])
        // one look is not a verdict
        assertEquals(TypedVerdict.Decision.LookAgain to 1, cases[1])
        assertEquals(TypedVerdict.Decision.Differs("xyz") to 2, cases[2])
        assertEquals(TypedVerdict.Decision.Unread("still_changing", "x30", "x29") to 31, cases[3])
        assertEquals(TypedVerdict.Decision.Unread("field_left", null, null) to 1, cases[4])
        assertEquals(TypedVerdict.Decision.Differs("adaX") to 3, cases[5])
        assertEquals(TypedVerdict.Decision.Differs("ad") to 31, cases[6])
        // before the bound the same short read is looked at again
        assertEquals(TypedVerdict.Decision.LookAgain, TypedVerdict.decide("", listOf(r("ad"), r("ad")), "ada", false, 2_900, 3_000))
    }

    /**
     * A field that held other text shows it until the app puts the new value
     * in: two such reads are text still on its way, not a field that differs.
     */
    @Test
    fun the_text_from_before_is_looked_at_again_until_the_bound() {
        val late = run(List(12) { r("old") } + listOf(r("oldada"), r("oldada")), before = "old")
        assertEquals(TypedVerdict.Decision.Matched("oldada") to 14, late)
        // never replaced: it differs, and only at the bound
        assertEquals(TypedVerdict.Decision.Differs("old") to 31, run(List(40) { r("old") }, before = "old"))
        // a masked field, by its length alone
        val masked = List(3) { r("•••") }
        assertEquals(TypedVerdict.Decision.LookAgain, TypedVerdict.decide("•••", masked, "ada", true, 2_900, 3_000))
        assertEquals(TypedVerdict.Decision.Differs("•••"), TypedVerdict.decide("•••", masked, "ada", true, 3_000, 3_000))
        // the pair: other text that is neither is judged at its second read
        assertEquals(TypedVerdict.Decision.Differs("odd") to 2, run(listOf(r("odd"), r("odd")), before = "old"))
    }

    @Test
    fun a_field_that_takes_the_text_at_once_is_read_twice_with_one_pause() {
        var reads = 0
        val pauses = mutableListOf<Long>()
        var now = 0L
        val judged = TypedVerdict.judge(
            "", "abc", false, TypedVerdict.READ_INTERVAL_MS, TypedVerdict.READ_BOUND_MS,
            { reads++; r("abc") },
            { now },
            { pauses += it; now += it },
        )
        assertEquals(TypedVerdict.Decision.Matched("abc"), judged.decision)
        assertEquals(2, reads)
        assertEquals(listOf(100L), pauses)
    }

    @Test
    fun a_budget_spent_before_the_reads_still_reads_twice() {
        for (bound in listOf(0L, -250L)) {
            var reads = 0
            var now = 0L
            val judged = TypedVerdict.judge("", "abc", false, 100, bound, { reads++; r("abc") }, { now }, { now += it })
            assertEquals("$bound", TypedVerdict.Decision.Matched("abc"), judged.decision)
            assertEquals("$bound", 2, reads)
        }
        // the reads after a chunk that missed: a field still changing names both reads
        var n = 0
        var now = 0L
        val rs = TypedVerdict.gatherReadings(100, 0, { r("x${n++}") }, TypedVerdict::lastTwoEqual, { now }, { now += it })
        assertEquals(TypedVerdict.Decision.Unread("still_changing", "x1", "x0"), TypedVerdict.settled(rs))
    }

    @Test
    fun the_reads_after_the_keys_keep_to_what_is_left_of_the_budget() {
        assertEquals(listOf(3_000L, 250L, -40L), listOf(TypedVerdict.readBound(3_000, Long.MAX_VALUE), TypedVerdict.readBound(3_000, 250), TypedVerdict.readBound(3_000, -40)))
        var n = 0
        var now = 0L
        val rs = TypedVerdict.gatherReadings(100, TypedVerdict.readBound(3_000, 250), { r("x${n++}") }, TypedVerdict::lastTwoEqual, { now }, { now += it })
        // begun at 0, 100, 200 and 300; the one at 300 is the look past the 250
        assertEquals(listOf(4L, 300L), listOf(rs.size.toLong(), now))
        assertEquals(TypedVerdict.Decision.Unread("still_changing", "x3", "x2"), TypedVerdict.settled(rs))
        n = 0
        now = 0L
        val spent = TypedVerdict.gatherReadings(100, TypedVerdict.readBound(3_000, -40), { r("x${n++}") }, TypedVerdict::lastTwoEqual, { now }, { now += it })
        assertEquals(2, spent.size)
        assertEquals(TypedVerdict.Decision.Unread("still_changing", "x1", "x0"), TypedVerdict.settled(spent))
    }

    @Test
    fun a_read_that_outlasts_the_bound_is_still_followed_by_a_second() {
        fun judge(text: (Int) -> ChunkedInput.Reading): Pair<TypedVerdict.Decision, Int> {
            var now = 0L
            var reads = 0
            val judged = TypedVerdict.judge(
                "", "abc", false, 100, TypedVerdict.readBound(3_000, 0),
                { now += 150; text(reads++) },
                { now },
                { now += it },
            )
            return judged.decision to reads
        }
        val cases = listOf(
            judge { r("abc") },
            judge { n -> r("x$n") },
            judge { r("", present = false) },
        )
        assertEquals(3, cases.size)
        assertEquals(TypedVerdict.Decision.Matched("abc") to 2, cases[0])
        assertEquals(TypedVerdict.Decision.Unread("still_changing", "x1", "x0") to 2, cases[1])
        // the pair: where one read is the answer, one read is enough
        assertEquals(TypedVerdict.Decision.Unread("field_left", null, null) to 1, cases[2])
    }

    @Test
    fun a_clock_that_jumps_past_the_bound_still_leaves_two_reads_and_a_verdict() {
        var now = 0L
        val nowMs = { now += 10_000; now }
        val pauses = mutableListOf<Long>()
        val pause = { ms: Long -> pauses += ms; Unit }
        var reads = 0
        val judged = TypedVerdict.judge("", "abc", false, 100, 3_000, { reads++; r("abc") }, nowMs, pause)
        assertEquals(TypedVerdict.Decision.Matched("abc"), judged.decision)
        assertTrue(judged.decision != TypedVerdict.Decision.LookAgain)
        assertEquals(2, reads)
        assertEquals(listOf(100L), pauses)

        var n = 0
        val rs = TypedVerdict.gatherReadings(100, 3_000, { r("x${n++}") }, TypedVerdict::lastTwoEqual, nowMs, pause)
        assertEquals(2, rs.size)
        assertEquals(TypedVerdict.Decision.Unread("still_changing", "x1", "x0"), TypedVerdict.settled(rs))

        // the pair: where one read is the answer, no second is taken
        pauses.clear()
        reads = 0
        val gone = TypedVerdict.judge("", "abc", false, 100, 3_000, { reads++; r("", present = false) }, nowMs, pause)
        assertEquals(TypedVerdict.Decision.Unread("field_left", null, null) to 1, gone.decision to reads)
        assertEquals(emptyList<Long>(), pauses)
        reads = 0
        val moved = TypedVerdict.judge("", "abc", false, 100, 3_000, { reads++; r("a", focused = false) }, nowMs, pause)
        assertEquals(TypedVerdict.Decision.Unread("focus_moved", "a", null) to 1, moved.decision to reads)
        val left = TypedVerdict.gatherReadings(100, 3_000, { r("", present = false) }, { false }, nowMs, pause)
        assertEquals(1, left.size)
    }

    @Test
    fun the_set_path_judges_against_reads_when_given() {
        fun set(reads: String?) = TypedVerdict.judge("", TypedVerdict.want(reads, "abc"), false, 100, 3_000, { r("ABC") }, { 0L }, {}).decision
        val both = listOf(set("ABC"), set(null))
        assertEquals(2, both.size)
        assertEquals(TypedVerdict.Decision.Matched("ABC"), both[0])
        assertEquals(TypedVerdict.Decision.Differs("ABC"), both[1])
    }
}
