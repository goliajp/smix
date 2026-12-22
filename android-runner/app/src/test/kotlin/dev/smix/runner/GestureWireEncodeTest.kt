// Response-body encode coverage for the touch gestures in
// SmixHttpServer.serve. Assertions parse the emitted string back through
// JSONObject — key order is not part of the wire contract.
//
// Contract cross-checks (smix-runner-client):
// - /tap-by-id → client reads `ok: bool`, and `seen` with `timeRanOut`
// - /tap-at-norm-coord, /swipe-at-norm-coord, /swipe-once → client reads
//   `ok: bool` through OkEnvelope

package dev.smix.runner

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

private val NO_CHAIN = HitChain.Reading.Read(HitChain.Reader.ACCESSIBILITY, emptyList(), emptyList())

class GestureWireEncodeTest {
    // MARK: - /tap-at-norm-coord

    @Test
    fun tapAtNormCoordSuccessShape() {
        val obj = JSONObject(RunnerWire.tapAtNormCoordBody(true, 1080, 2400, 540, 1200, NO_CHAIN))
        assertEquals("ok", obj.getString("status"))
        assertEquals(1080, obj.getInt("displayWidth"))
        assertEquals(2400, obj.getInt("displayHeight"))
        assertEquals(540, obj.getInt("x"))
        assertEquals(1200, obj.getInt("y"))
    }

    @Test
    fun tapAtNormCoordFailureStatus() {
        val obj = JSONObject(RunnerWire.tapAtNormCoordBody(false, 1080, 2400, 0, 0, NO_CHAIN))
        assertEquals("click_returned_false", obj.getString("status"))
    }

    // MARK: - /swipe-at-norm-coord + /swipe-once

    @Test
    fun swipeAtNormCoordNestsFromTo() {
        val q = RunnerWire.SwipeQuad(10, 20, 30, 40)
        val obj = JSONObject(RunnerWire.swipeAtNormCoordBody(true, q))
        assertEquals("ok", obj.getString("status"))
        assertEquals(10, obj.getJSONObject("from").getInt("x"))
        assertEquals(20, obj.getJSONObject("from").getInt("y"))
        assertEquals(30, obj.getJSONObject("to").getInt("x"))
        assertEquals(40, obj.getJSONObject("to").getInt("y"))
    }

    @Test
    fun swipeOnceCarriesDirectionAndFailureStatus() {
        val q = RunnerWire.SwipeQuad(540, 1680, 540, 720)
        val obj = JSONObject(RunnerWire.swipeOnceBody(false, "down", q))
        assertEquals("swipe_returned_false", obj.getString("status"))
        assertEquals("down", obj.getString("direction"))
        assertEquals(1680, obj.getJSONObject("from").getInt("y"))
        assertEquals(720, obj.getJSONObject("to").getInt("y"))
    }

    // MARK: - /tap-by-id (Rust client reads `ok`)

    @Test
    fun tapByIdOkTrueShape() {
        val obj = JSONObject(RunnerWire.tapByIdBody(true, "submit-btn", "a11y", true, true, 140))
        assertTrue(obj.getBoolean("ok"))
        assertEquals("submit-btn", obj.getString("id"))
        assertEquals("a11y", obj.getString("path"))
        assertTrue(obj.getBoolean("saw_node"))
        assertTrue(obj.getBoolean("saw_action_click"))
        assertEquals(140L, obj.getLong("lookedMs"))
    }

    @Test
    fun tapByIdOkFalseOnMiss() {
        val obj = JSONObject(RunnerWire.tapByIdBody(false, "ghost", "none", false, false, 1_600))
        assertFalse(obj.getBoolean("ok"))
        assertEquals("none", obj.getString("path"))
        assertFalse(obj.has("seen"))
        assertFalse(obj.has("timeRanOut"))
    }

    @Test
    fun tapByIdTimeRanOutSaysTheElementWasSeen() {
        val obj = JSONObject(RunnerWire.tapByIdBody(false, "go", "none", true, true, 28_075, timeRanOut = true))
        assertEquals("not-hittable", obj.getString("seen"))
        assertTrue(obj.getBoolean("timeRanOut"))
    }
}
