package dev.smix.runner

import org.json.JSONArray
import org.json.JSONObject
import dev.smix.runner.RunnerWire.SwipeQuad

internal object GestureWire {
    // ---- response encode ----

    // `ok` + `runnerVersion` are what the Rust HealthResponse reads;
    // `status`/`runner`/`version` stay for existing shell probes.
    /// `GET /display` — the screen's size in pixels and how many pixels
    /// make a device-independent point. The host turns every box into
    /// points with the second, so a tolerance means the same on every
    /// phone.
    fun displayBody(width: Int, height: Int, pixelsPerPoint: Float): String = JSONObject()
        .put("width", width)
        .put("height", height)
        .put("pixelsPerPoint", pixelsPerPoint.toDouble())
        .toString()

    fun healthBody(version: String): String = JSONObject()
        .put("ok", true)
        .put("status", "ok")
        .put("runner", "smix-android-runner")
        .put("version", version)
        .put("runnerVersion", version)
        .toString()

    // `ok` AND `status`, and the first of those is new. These bodies
    // carried the injection result in a `status` string that nothing on
    // the host reads — `OkEnvelope` looks for `ok` and takes its absence
    // for success, so a touch that was never injected arrived as a
    // passing tap. `status` stays for shell probes.
    fun tapAtNormCoordBody(
        ok: Boolean,
        displayWidth: Int,
        displayHeight: Int,
        x: Int,
        y: Int,
        landing: HitChain.Reading,
    ): String =
        JSONObject()
            .put("ok", ok)
            .put("status", if (ok) "ok" else "click_returned_false")
            .put("displayWidth", displayWidth)
            .put("displayHeight", displayHeight)
            .put("x", x)
            .put("y", y)
            .withChain(landing)
            .toString()

    /// The reader a tap was aimed from: `aimedBy` in its body.
    fun decodeAimedBy(payload: String): HitChain.Reader =
        HitChain.Reader.named(JSONObject(payload).optString("aimedBy").ifEmpty { null })

    /// `/drag-at-norm-coord`: whether every event of the touch went in.
    fun dragBody(ok: Boolean): String = JSONObject().put("ok", ok).toString()

    /// `/pinch-at-norm-coord`: `ok` and where both fingers started and ended.
    fun pinchBody(ok: Boolean, plan: PinchGesture.Plan): String = JSONObject()
        .put("ok", ok)
        .put("fingers", JSONObject().put("from", fingerPair(plan.start)).put("to", fingerPair(plan.end)))
        .toString()

    private fun fingerPair(f: PinchGesture.Fingers): JSONArray = JSONArray()
        .put(JSONObject().put("x", Math.round(f.first.x)).put("y", Math.round(f.first.y)))
        .put(JSONObject().put("x", Math.round(f.second.x)).put("y", Math.round(f.second.y)))

    fun mouseBody(ok: Boolean, kind: MouseGesture.Kind, injected: Boolean): String = JSONObject()
        .put("ok", ok)
        .put("kind", kind.wire)
        .put("injected", injected)
        .toString()

    fun windowSizeBody(ok: Boolean, widthDp: Int, heightDp: Int, pkg: String): String = JSONObject()
        .put("ok", ok)
        .put("widthDp", widthDp)
        .put("heightDp", heightDp)
        .put("package", pkg)
        .toString()

    fun windowBoundsBody(pkg: String, window: WindowResize.Box, display: WindowResize.Box): String = JSONObject()
        .put("ok", true)
        .put("package", pkg)
        .put("left", window.left)
        .put("top", window.top)
        .put("right", window.right)
        .put("bottom", window.bottom)
        .put("displayWidth", display.width)
        .put("displayHeight", display.height)
        .toString()

    fun swipeAtNormCoordBody(ok: Boolean, q: SwipeQuad): String = JSONObject()
        .put("ok", ok)
        .put("status", if (ok) "ok" else "swipe_returned_false")
        .put("from", JSONObject().put("x", q.x1).put("y", q.y1))
        .put("to", JSONObject().put("x", q.x2).put("y", q.y2))
        .toString()

    fun swipeOnceBody(ok: Boolean, direction: String, q: SwipeQuad): String = JSONObject()
        .put("ok", ok)
        .put("status", if (ok) "ok" else "swipe_returned_false")
        .put("direction", direction)
        .put("from", JSONObject().put("x", q.x1).put("y", q.y1))
        .put("to", JSONObject().put("x", q.x2).put("y", q.y2))
        .toString()

    /// `app` is the package the probe answered for — the one the caller
    /// named, or the one holding the focus when it named none. The host
    /// needs it to tell the app's windows from everyone else's.
    /// `library` is the smix release the app's probe was built from; null
    /// for a probe too old to say.
    /// `sampleLateMs` is how long ago the probe's sampler last looked, and
    /// `framesPending` whether a Compose root has work waiting for a frame;
    /// each null for a probe too old to say.
    fun probePresentBody(
        app: String,
        version: String,
        roots: Int,
        quietMs: Long,
        library: String? = null,
        sampleLateMs: Long? = null,
        framesPending: Boolean? = null,
    ): String =
        JSONObject()
            .put("present", true)
            .put("app", app)
            .put("version", version)
            .put("roots", roots)
            .put("quietMs", quietMs)
            .apply { if (library != null) put("library", library) }
            .apply { if (sampleLateMs != null) put("sampleLateMs", sampleLateMs) }
            .apply { if (framesPending != null) put("framesPending", framesPending) }
            .toString()

    fun pressKeyBody(ok: Boolean, key: String, keyCode: Int): String = JSONObject()
        .put("ok", ok)
        .put("status", if (ok) "ok" else "key_not_injected")
        .put("key", key)
        .put("keyCode", keyCode)
        .toString()

    // `ok` is the field the Rust client reads on every act route
    // (OkEnvelope) and the shape the iOS runner emits. These two used to
    // answer with a `status` string, so their success and failure looked
    // identical to the host. `status` stays alongside for shell probes.
    // `settledBy` and `saw` are the fields the iOS runner's /back
    // already emits and the host already reads (HttpRunnerClient::back
    // prints them beside the failure they explain), so answering in the
    // same words costs the Rust side nothing. `injected` is the
    // UiAutomator boolean this route used to answer with: kept, because
    // "the key never went in" and "it went in and nothing moved" are
    // different problems, and demoted, because neither of them is what
    // `ok` was being asked.
    fun backBody(ok: Boolean, settledBy: String, saw: String, injected: Boolean): String =
        JSONObject()
            .put("ok", ok)
            .put("status", if (ok) "ok" else settledBy)
            .put("settledBy", settledBy)
            .put("saw", saw)
            .put("injected", injected)
            .toString()

    // `saw` is the field the iOS runner says the same in
    fun hideKeyboardBody(ok: Boolean, saw: String): String = JSONObject()
        .put("ok", ok)
        .put("status", if (ok) "ok" else "press_back_returned_false")
        .put("saw", saw)
        .toString()

    fun statusOkBody(): String = JSONObject().put("status", "ok").toString()

    // the rotation the display was left in, and whether it is the one
    // asked for; the rotation rules are in [Orientation]
    fun setOrientationBody(ok: Boolean, orientation: String, rotation: Int, saw: String? = null): String = JSONObject()
        .put("ok", ok)
        .put("status", if (ok) "ok" else "rotation_did_not_take")
        .put("orientation", orientation)
        .put("rotation", rotation)
        .apply { if (!ok) put("error", "rotation_did_not_take").put("saw", saw ?: "no detail given") }
        .toString()

    fun tapByIdBody(
        ok: Boolean,
        id: String,
        path: String,
        sawNode: Boolean,
        sawActionClick: Boolean,
    ): String = JSONObject()
        .put("ok", ok)
        .put("id", id)
        .put("path", path)
        .put("saw_node", sawNode)
        .put("saw_action_click", sawActionClick)
        .toString()

    fun doubleTapBody(ok: Boolean, x: Int, y: Int, landing: HitChain.Reading): String = JSONObject()
        .put("ok", ok)
        .put("status", if (ok) "ok" else "tap_not_injected")
        .put("x", x)
        .put("y", y)
        .withChain(landing)
        .toString()

    fun longPressBody(ok: Boolean, x: Int, y: Int, durationMs: Long, landing: HitChain.Reading): String = JSONObject()
        .put("ok", ok)
        .put("status", if (ok) "ok" else "press_not_injected")
        .put("x", x)
        .put("y", y)
        .put("durationMs", durationMs)
        .withChain(landing)
        .toString()

    /// What the field held before and after, beside the verdict. A masked
    /// field is reported by length only: its node shows bullets, and the
    /// wire is no place to start carrying what a password field holds.
    fun inputTextBody(
        ok: Boolean,
        text: String,
        before: String,
        held: String,
        masked: Boolean,
        chunks: Int = 1,
        retyped: Int = 0,
        method: String = "type",
    ): String {
        val obj = JSONObject()
            .put("ok", ok)
            .put("status", if (ok) "ok" else "text_did_not_land")
            .put("method", method)
            .put("chunks", chunks)
            .put("retyped", retyped)
        if (masked) {
            obj.put("textLength", text.length).put("beforeLength", before.length).put("heldLength", held.length)
        } else {
            obj.put("text", text).put("before", before).put("held", held)
        }
        return obj.toString()
    }
}
