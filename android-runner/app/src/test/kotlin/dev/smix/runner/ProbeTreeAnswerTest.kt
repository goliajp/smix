package dev.smix.runner

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ProbeTreeAnswerTest {
    private fun why(answer: Pair<Int, String>): String =
        JSONObject(answer.second).getString("why")

    @Test
    fun noAppIsNotFoundAndSaysSo() {
        val got = ProbeTreeAnswer.answer(null) { ProbeTree.Roots("[]") }
        assertEquals("no app named: $got", 404, got.first)
        assertEquals("no app", JSONObject(got.second).getString("error"))
        assertTrue(why(got).isNotEmpty())
        assertEquals(404, ProbeTreeAnswer.answer("") { ProbeTree.Roots("[]") }.first)
    }

    @Test
    fun aProbeThatAnsweredWithoutATreeIsUnavailable() {
        val got = ProbeTreeAnswer.answer("dev.smix.fixture") { ProbeTree.of("dev.smix.fixture", null, null, null) }
        assertEquals("a probe with no tree: $got", 503, got.first)
        assertTrue(why(got), why(got).contains("dev.smix.fixture"))
    }

    @Test
    fun anAppWithoutAProbeIsNotFound() {
        val got = ProbeTreeAnswer.answer("com.android.settings") { ProbeTree.NoProbe }
        assertEquals("an app with no probe: $got", 404, got.first)
        assertTrue(why(got), why(got).contains("no smix probe"))
    }

    @Test
    fun aProbeThatFailedIsAnErrorNamingWhatWasThrown() {
        val got = ProbeTreeAnswer.answer("dev.smix.fixture") {
            throw IllegalStateException("provider died")
        }
        assertEquals("a probe that threw: $got", 500, got.first)
        assertTrue(why(got), why(got).contains("IllegalStateException"))
    }

    @Test
    fun whatAnOlderProbeThrowsKeepsItsStatusAndLosesItsMessage() {
        val said = "asking com.a's probe for its tree threw java.lang"
        val bad = ProbeTreeAnswer.answer("com.a") { throw IllegalArgumentException("Unknown authority hunter2") }
        assertEquals(404 to "$said.IllegalArgumentException", bad.first to why(bad))
        assertEquals("probe failed", JSONObject(bad.second).getString("error"))
        val failed = ProbeTreeAnswer.answer("com.a") { throw IllegalStateException("field says hunter2") }
        assertEquals(500 to "$said.IllegalStateException", failed.first to why(failed))
    }

    @Test
    fun onlyAReasonIsPassedOn() {
        fun refused(reason: String?, error: String?): String {
            val got = ProbeTreeAnswer.answer("com.a") { ProbeTree.of("com.a", null, reason, error) }
            assertEquals(503 to "no tree", got.first to JSONObject(got.second).getString("error"))
            return why(got)
        }
        val words = "the probe could not read the tree: java.lang.IllegalStateException"
        assertEquals("com.a's probe answered without a tree: $words", refused(words, words))
        assertEquals("com.a's probe answered with an error", refused(null, "$words: field says hunter2"))
        assertEquals("com.a's probe answered without a tree", refused(null, null))
    }

    @Test
    fun anEmptyScreenIsATreeNotARefusal() {
        assertEquals(200 to "[]", ProbeTreeAnswer.answer("dev.smix.fixture") { ProbeTree.of("dev.smix.fixture", "[]", null, null) })
    }
}
