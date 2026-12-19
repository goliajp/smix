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
        val got = ProbeTreeAnswer.answer(null) { ProbeTree.of("[]", null) }
        assertEquals("no app named: $got", 404, got.first)
        assertEquals("no app", JSONObject(got.second).getString("error"))
        assertTrue(why(got).isNotEmpty())
        assertEquals(404, ProbeTreeAnswer.answer("") { ProbeTree.of("[]", null) }.first)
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
    fun whatTheAppsCodeThrewIsNamedWithoutItsMessage() {
        val failed = ProbeTreeAnswer.answer("dev.smix.fixture") { throw IllegalStateException("field says hunter2") }
        assertEquals(500, failed.first)
        assertEquals("asking dev.smix.fixture's probe for its tree threw java.lang.IllegalStateException", why(failed))
        val bad = ProbeTreeAnswer.answer("dev.smix.fixture") { throw IllegalArgumentException("field says hunter2") }
        assertEquals(404 to "dev.smix.fixture carries no smix probe", bad.first to why(bad))
        val none = ProbeTreeAnswer.answer("com.a") { throw IllegalArgumentException(ProbeTreeAnswer.noProvider("com.a")) }
        assertEquals("com.a carries no smix probe (Unknown authority com.a.smixprobe)", why(none))
    }

    /// What the 503 says when the probe's `error` is `error`.
    private fun refusedWith(error: String?): String {
        val got = ProbeTreeAnswer.answer("com.a") { ProbeTree.of(null, error) }
        assertEquals(503 to "no tree", got.first to JSONObject(got.second).getString("error"))
        return why(got)
    }

    @Test
    fun theProbesOwnReasonIsPassedOnAsItIs() {
        val own = listOf(
            "smix probe refuses com.other: it answers the host app, its instrumentation, and adb, and this is none of them",
            "the app's main thread did not take the probe's read in time, and the screen has changed since the last one it took",
            "unknown method: tree",
        )
        for (text in own) {
            assertEquals("com.a's probe answered without a tree: $text", refusedWith(text))
            assertEquals(text, ProbeTree.of(null, text).refused)
        }
        assertEquals("com.a's probe answered without a tree", refusedWith(null))
    }

    @Test
    fun ofAnExceptionOnlyItsClassIsPassedOn() {
        val bare = "the probe could not read the tree"
        fun expect(want: String, thrown: String) {
            assertEquals(want, ProbeTree.of(null, "$bare: $thrown").refused)
            assertEquals("com.a's probe answered without a tree: $want", refusedWith("$bare: $thrown"))
        }
        expect("$bare: java.lang.IllegalStateException", IllegalStateException("hunter2").toString())
        expect("$bare: java.lang.IllegalStateException", IllegalStateException().toString())
        expect("$bare: java.lang.IllegalStateException", IllegalStateException("a: b\nhunter2\n\tat c.D").toString())
        expect("$bare: android.content.res.Resources\$NotFoundException", "android.content.res.Resources\$NotFoundException: hunter2")
        for (printed in listOf(
            "hunter2", "", "password: hunter2", "jane.Doe: hunter2", "Password is hunter2",
            "java.lang.IllegalStateException hunter2", "java.lang.IllegalStateException\nhunter2",
            "hunter2: java.lang.IllegalStateException", "null",
        )) {
            expect(bare, object : RuntimeException() { override fun toString() = printed }.toString())
        }
    }

    @Test
    fun anEmptyScreenIsATreeNotARefusal() {
        assertEquals(200 to "[]", ProbeTreeAnswer.answer("dev.smix.fixture") { ProbeTree.of("[]", null) })
    }
}
