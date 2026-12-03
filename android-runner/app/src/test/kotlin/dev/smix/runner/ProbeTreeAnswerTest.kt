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
        val got = ProbeTreeAnswer.answer(null) { "[]" }
        assertEquals("no app named: $got", 404, got.first)
        assertEquals("no app", JSONObject(got.second).getString("error"))
        assertTrue(why(got).isNotEmpty())
        assertEquals(404, ProbeTreeAnswer.answer("") { "[]" }.first)
    }

    @Test
    fun aProbeThatAnsweredWithoutATreeIsUnavailable() {
        val got = ProbeTreeAnswer.answer("dev.smix.fixture") { null }
        assertEquals("a probe with no tree: $got", 503, got.first)
        assertTrue(why(got), why(got).contains("dev.smix.fixture"))
    }

    @Test
    fun anAppWithoutAProbeIsNotFound() {
        val got = ProbeTreeAnswer.answer("com.android.settings") {
            throw IllegalArgumentException("Unknown authority com.android.settings.smixprobe")
        }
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
    fun anEmptyScreenIsATreeNotARefusal() {
        assertEquals(200 to "[]", ProbeTreeAnswer.answer("dev.smix.fixture") { "[]" })
    }
}
