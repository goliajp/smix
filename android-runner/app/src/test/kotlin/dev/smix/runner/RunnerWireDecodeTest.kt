// Request-body decode coverage for every POST route in
// SmixHttpServer.serve. Malformed bodies must throw JSONException —
// serve()'s catch-all turns that into the 500 internal_error envelope.

package dev.smix.runner

import org.json.JSONException
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class RunnerWireDecodeTest {

    // MARK: - /tap-at-norm-coord + /double-tap-at-norm-coord

    @Test
    fun normCoordDecodesBothAxes() {
        val req = RunnerWire.decodeNormCoord("""{"nx":0.25,"ny":0.75}""")
        assertEquals(0.25, req.nx, 0.0)
        assertEquals(0.75, req.ny, 0.0)
    }

    @Test
    fun normCoordMissingNyThrows() {
        assertThrows(JSONException::class.java) {
            RunnerWire.decodeNormCoord("""{"nx":0.25}""")
        }
    }

    @Test
    fun normCoordNonJsonThrows() {
        assertThrows(JSONException::class.java) {
            RunnerWire.decodeNormCoord("not json")
        }
    }

    @Test
    fun normCoordEmptyBodyThrows() {
        assertThrows(JSONException::class.java) {
            RunnerWire.decodeNormCoord("{}")
        }
    }

    // MARK: - /swipe-at-norm-coord

    @Test
    fun swipeAtNormCoordDecodesAllFourFields() {
        val req = RunnerWire.decodeSwipeAtNormCoord(
            """{"fromNx":0.1,"fromNy":0.2,"toNx":0.3,"toNy":0.4}""",
        )
        assertEquals(0.1, req.fromNx, 0.0)
        assertEquals(0.2, req.fromNy, 0.0)
        assertEquals(0.3, req.toNx, 0.0)
        assertEquals(0.4, req.toNy, 0.0)
    }

    @Test
    fun swipeAtNormCoordMissingToNyThrows() {
        assertThrows(JSONException::class.java) {
            RunnerWire.decodeSwipeAtNormCoord("""{"fromNx":0.1,"fromNy":0.2,"toNx":0.3}""")
        }
    }

    // MARK: - /swipe-once

    @Test
    fun swipeOnceDecodesDirection() {
        assertEquals("down", RunnerWire.decodeSwipeOnce("""{"direction":"down"}"""))
    }

    @Test
    fun swipeOnceMissingDirectionThrows() {
        assertThrows(JSONException::class.java) {
            RunnerWire.decodeSwipeOnce("{}")
        }
    }

    // MARK: - /press-key

    @Test
    fun pressKeyDecodesKey() {
        assertEquals("return", RunnerWire.decodePressKey("""{"key":"return"}"""))
    }

    @Test
    fun pressKeyMissingKeyThrows() {
        assertThrows(JSONException::class.java) {
            RunnerWire.decodePressKey("{}")
        }
    }

    // MARK: - /set-orientation

    @Test
    fun setOrientationDecodesLiteral() {
        assertEquals(
            "landscapeLeft",
            RunnerWire.decodeSetOrientation("""{"orientation":"landscapeLeft"}"""),
        )
    }

    // MARK: - /tap-by-id

    @Test
    fun tapByIdDecodesId() {
        assertEquals(TapById.Request("submit-btn", null), RunnerWire.decodeTapById("""{"id":"submit-btn"}"""))
        assertEquals(TapById.Request("submit-btn", 0), RunnerWire.decodeTapById("""{"id":"submit-btn","lookBoundMs":0}"""))
        assertEquals(TapById.Request("submit-btn", 700), RunnerWire.decodeTapById("""{"id":"submit-btn","lookBoundMs":700}"""))
    }

    @Test
    fun tapByIdMissingIdThrows() {
        assertThrows(JSONException::class.java) {
            RunnerWire.decodeTapById("{}")
        }
    }

    // MARK: - /long-press-at-norm-coord

    @Test
    fun longPressDecodesExplicitDuration() {
        val req = RunnerWire.decodeLongPressAtNormCoord(
            """{"nx":0.5,"ny":0.5,"durationMs":1200}""",
        )
        assertEquals(0.5, req.nx, 0.0)
        assertEquals(0.5, req.ny, 0.0)
        assertEquals(1200L, req.durationMs)
    }

    @Test
    fun longPressDurationDefaultsTo500() {
        val req = RunnerWire.decodeLongPressAtNormCoord("""{"nx":0.5,"ny":0.5}""")
        assertEquals(500L, req.durationMs)
    }

    @Test
    fun longPressMissingNxThrows() {
        assertThrows(JSONException::class.java) {
            RunnerWire.decodeLongPressAtNormCoord("""{"ny":0.5}""")
        }
    }

    // MARK: - /input-text

    @Test
    fun inputTextDecodesText() {
        assertEquals(
            "hello world",
            RunnerWire.decodeInputText("""{"text":"hello world"}""").text,
        )
    }

    @Test
    fun inputTextDecodesTheHostsBudget() {
        assertEquals(42_000L, RunnerWire.decodeInputText("""{"text":"x","budgetMs":42000}""").budgetMs)
        assertEquals(null, RunnerWire.decodeInputText("""{"text":"x"}""").budgetMs)
    }

    @Test
    fun inputTextIsTypedUnlessSetIsAskedFor() {
        assertEquals(false, RunnerWire.decodeInputText("""{"text":"x"}""").setText)
        assertEquals(false, RunnerWire.decodeInputText("""{"text":"x","method":"type"}""").setText)
        assertEquals(true, RunnerWire.decodeInputText("""{"text":"x","method":"setText"}""").setText)
    }

    @Test
    fun inputTextRefusesAMethodItDoesNotKnow() {
        val e = assertThrows(IllegalArgumentException::class.java) {
            RunnerWire.decodeInputText("""{"text":"x","method":"paste"}""")
        }
        assertEquals("method must be type or setText, not paste", e.message)
    }

    @Test
    fun inputTextRefusesAReadIntervalOutsideOneToAThousand() {
        fun interval(raw: String) = RunnerWire.decodeInputText("""{"text":"x","readIntervalMs":$raw}""").readIntervalMs
        fun refusal(raw: String) = "readIntervalMs must be a whole number of milliseconds from 1 to 1000, not $raw"
        assertEquals(100L, RunnerWire.decodeInputText("""{"text":"x"}""").readIntervalMs)
        assertEquals(listOf(1L, 250L, 1000L), listOf("1", "250", "1000").map(::interval))
        val refused = listOf("0", "-5", "5000", "\"100\"", "1.5")
        val messages = refused.map { raw -> assertThrows(IllegalArgumentException::class.java) { interval(raw) }.message }
        assertEquals(5, messages.size)
        assertEquals(listOf(refusal("0"), refusal("-5"), refusal("5000"), refusal("100"), refusal("1.5")), messages)
        val body = TypedRequest.decoded("""{"text":"x","readIntervalMs":0}""", RunnerWire::decodeInputText)
        val bad = body as TypedRequest.Decoded.BadRequest
        assertEquals(400, bad.status)
        val json = JSONObject(bad.body)
        assertEquals(listOf("bad_request", refusal("0")), listOf(json.getString("error"), json.getString("message")))
        // the pair: the bound is taken as sent, the refusal is on the pause only
        assertEquals(60_000L, RunnerWire.decodeInputText("""{"text":"x","readBoundMs":60000}""").readBoundMs)
    }

    @Test
    fun inputTextMissingTextThrows() {
        assertThrows(JSONException::class.java) {
            RunnerWire.decodeInputText("{}")
        }
    }

    // MARK: - /foreground

    @Test
    fun foregroundDecodesBundleId() {
        assertEquals(
            "com.example.app",
            RunnerWire.decodeForeground("""{"bundleId":"com.example.app"}"""),
        )
    }

    @Test
    fun foregroundMissingBundleIdThrows() {
        assertThrows(JSONException::class.java) {
            RunnerWire.decodeForeground("{}")
        }
    }

    // MARK: - /find-text-by-ocr

    @Test
    fun ocrTargetDecodesTextIgnoringVisionArgs() {
        assertEquals(
            "Sign In",
            RunnerWire.decodeOcrTarget(
                """{"text":"Sign In","locales":["en"],"recognition_level":"accurate"}""",
            ),
        )
    }

    @Test
    fun ocrTargetMissingTextThrows() {
        assertThrows(JSONException::class.java) {
            RunnerWire.decodeOcrTarget("""{"locales":["en"]}""")
        }
    }

    @Test
    fun systemPopupAction_readsTheCamelCaseKeysTheRustClientSends() {
        val req = RunnerWire.decodeSystemPopupAction(
            """{"popupId":"android-popup-0","buttonId":"allow"}"""
        )
        assertEquals("android-popup-0", req.popupId)
        assertEquals("allow", req.buttonId)
    }

    @Test(expected = org.json.JSONException::class)
    fun systemPopupAction_rejectsTheOldSnakeCaseKeys() {
        // The route read popup_id/button_id for as long as it existed,
        // 500ing every real client request. camelCase is the contract.
        RunnerWire.decodeSystemPopupAction("""{"popup_id":"p","button_id":"b"}""")
    }

    @Test
    fun aKeyCombinationNamesItsKeyAsKeyEventDoesAndTheModifiersHeld() {
        val c = RunnerWire.decodeKeyCombo("""{"key":"S","ctrl":true,"shift":true}""")
        assertEquals(RunnerWire.KeyCombo("S", ctrl = true, shift = true, alt = false, meta = false), c)
        assertEquals(false, RunnerWire.decodeKeyCombo("""{"key":"DPAD_LEFT"}""").ctrl)
        val e = assertThrows(IllegalArgumentException::class.java) {
            RunnerWire.decodeKeyCombo("""{"key":"s"}""")
        }
        assertTrue(e.message!!, e.message!!.contains("KeyEvent name"))
    }
}
