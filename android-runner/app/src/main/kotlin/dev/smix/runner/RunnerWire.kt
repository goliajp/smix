// Pure wire logic for the Android runner HTTP surface: request-body
// decode + response-body encode for the SmixHttpServer routes in
// RunnerTest.kt (androidTest).
//
// Deliberately free of android.* imports so the whole file runs as a
// plain JVM unit test (`:app:testDebugUnitTest`). org.json comes from
// the Android framework at runtime and from the org.json:json test
// dependency on the JVM.
//
// Decode functions throw org.json.JSONException on malformed bodies;
// SmixHttpServer.serve's catch-all converts that to the 500
// internal_error envelope.

package dev.smix.runner

import org.json.JSONArray
import org.json.JSONObject

object RunnerWire {
    // ---- request decode ----

    data class NormCoord(val nx: Double, val ny: Double)

    fun decodeNormCoord(payload: String): NormCoord {
        val req = JSONObject(payload)
        return NormCoord(req.getDouble("nx"), req.getDouble("ny"))
    }

    data class SwipeCoords(
        val fromNx: Double,
        val fromNy: Double,
        val toNx: Double,
        val toNy: Double,
    )

    fun decodeSwipeAtNormCoord(payload: String): SwipeCoords {
        val req = JSONObject(payload)
        return SwipeCoords(
            req.getDouble("fromNx"),
            req.getDouble("fromNy"),
            req.getDouble("toNx"),
            req.getDouble("toNy"),
        )
    }

    fun decodeSwipeOnce(payload: String): String =
        JSONObject(payload).getString("direction")

    fun decodePressKey(payload: String): String =
        JSONObject(payload).getString("key")

    /// A key pressed with modifiers held: `key` is the KeyEvent name
    /// without `KEYCODE_` (`S`, `ENTER`, `DPAD_LEFT`, `F5`).
    data class KeyCombo(val key: String, val ctrl: Boolean, val shift: Boolean, val alt: Boolean, val meta: Boolean)

    fun decodeKeyCombo(payload: String): KeyCombo {
        val o = JSONObject(payload)
        val key = o.getString("key")
        require(key.isNotEmpty() && key.all { it.isUpperCase() || it.isDigit() || it == '_' }) {
            "key must be a KeyEvent name like S or DPAD_LEFT, not '$key'"
        }
        return KeyCombo(
            key,
            o.optBoolean("ctrl", false),
            o.optBoolean("shift", false),
            o.optBoolean("alt", false),
            o.optBoolean("meta", false),
        )
    }

    fun keyComboBody(ok: Boolean, combo: KeyCombo, keyCode: Int): String = JSONObject()
        .put("ok", ok)
        .put("key", combo.key)
        .put("keyCode", keyCode)
        .toString()

    fun decodeSetOrientation(payload: String): String =
        JSONObject(payload).getString("orientation")

    fun decodeTapById(payload: String): String =
        JSONObject(payload).getString("id")

    data class LongPressReq(val nx: Double, val ny: Double, val durationMs: Long)

    fun decodeLongPressAtNormCoord(payload: String): LongPressReq {
        val req = JSONObject(payload)
        return LongPressReq(
            req.getDouble("nx"),
            req.getDouble("ny"),
            req.optLong("durationMs", 500L),
        )
    }

    /// What to type, and — when the caller named a field — where they
    /// tapped to focus it.
    ///
    /// `focusAt` absent means "wherever focus is". That is what a bare
    /// `inputText` step means, and what a client older than this field
    /// sends, so it is a decision rather than an omission; see
    /// `focusAccepts`.
    /// `budgetMs` is how long the host will wait for the answer, less the
    /// time it keeps for the answer to arrive; null from a caller that
    /// named none, which leaves the typing unbounded as before.
    /// `setText` puts the text in with `ACTION_SET_TEXT` whatever it is;
    /// otherwise text `input text` can type is typed.
    data class InputTextRequest(
        val text: String,
        val focusIn: NormRect?,
        val budgetMs: Long?,
        val setText: Boolean = false,
    )

    /// The named element's own box, viewport-normalized.
    data class NormRect(val nx: Double, val ny: Double, val nw: Double, val nh: Double)

    fun decodeInputText(payload: String): InputTextRequest {
        val req = JSONObject(payload)
        val budgetMs = if (req.has("budgetMs")) req.getLong("budgetMs") else null
        val setText = when (val method = req.optString("method", "type")) {
            "type" -> false
            "setText" -> true
            else -> throw IllegalArgumentException("method must be type or setText, not $method")
        }
        return InputTextRequest(req.getString("text"), focusRect(req), budgetMs, setText)
    }

    /// The clear that precedes a fill needs the same target, or it
    /// empties the field that happened to have focus — measured on
    /// emulator-5554, a fill naming one field erased another.
    fun decodeClearText(payload: String): NormRect? =
        if (payload.isBlank()) null else focusRect(JSONObject(payload))

    private fun focusRect(req: JSONObject): NormRect? =
        if (req.has("focusRect")) {
            val a = req.getJSONArray("focusRect")
            NormRect(a.getDouble(0), a.getDouble(1), a.getDouble(2), a.getDouble(3))
        } else {
            null
        }

    /// Screen-pixel containment, edges included. A tap on the boundary
    /// focuses the field, so a point on the boundary belongs to it.
    fun nodeHoldsPoint(
        left: Int,
        top: Int,
        right: Int,
        bottom: Int,
        x: Int,
        y: Int,
    ): Boolean = x in left..right && y in top..bottom

    /// Do these two boxes share any area?
    ///
    /// Strictly: touching along an edge is not overlapping. Stacked
    /// fields share an edge by construction — a Compose column puts one
    /// input's bottom exactly on the next input's top — so counting
    /// contact as overlap accepted the field below the one that was
    /// named, which is the defect this check exists to stop. Measured:
    /// naming compose_input while compose_password held focus typed
    /// into the password field.
    fun boxesOverlap(
        aLeft: Int,
        aTop: Int,
        aRight: Int,
        aBottom: Int,
        bLeft: Int,
        bTop: Int,
        bRight: Int,
        bBottom: Int,
    ): Boolean = aLeft < bRight && bLeft < aRight && aTop < bBottom && bTop < aBottom

    /// Is this focused field the one the caller meant?
    ///
    /// With no box, yes — every focused field qualifies, which is the
    /// documented meaning of a fill with no selector. With a box, only a
    /// field that lies within what was named.
    ///
    /// Within, not containing the centre. A field named by the layout
    /// around it — the contentDescription on the wrapper and nothing on
    /// the input — resolves to the wrapper, whose centre can sit on a
    /// label; requiring the field to hold that point refused every fill
    /// in an app built that way. The two halves belong together: the
    /// permissive one alone would be a hole rather than a rule.
    fun focusAccepts(
        left: Int,
        top: Int,
        right: Int,
        bottom: Int,
        target: IntArray?,
    ): Boolean =
        if (target == null) {
            true
        } else {
            boxesOverlap(left, top, right, bottom, target[0], target[1], target[2], target[3])
        }

    fun decodeForeground(payload: String): String =
        JSONObject(payload).getString("bundleId")

    fun decodeOcrTarget(payload: String): String =
        JSONObject(payload).getString("text")

    // Keys are the Rust contract (SessionOpenRequest, camelCase).
    // `bundleId` / `activate` both carry #[serde(default)] on the Rust
    // side, so absent keys decode to ""/false rather than erroring; the
    // handler turns an empty bundleId into the 400 bad_request envelope
    // (mirrors the iOS SessionRoute.decodeOpen emptyBundleId path).
    data class SessionOpenReq(val bundleId: String, val activate: Boolean)

    fun decodeSessionOpen(payload: String): SessionOpenReq {
        val req = JSONObject(payload)
        return SessionOpenReq(
            req.optString("bundleId", ""),
            req.optBoolean("activate", false),
        )
    }

    // Shared by /session/close, /session/renew-activation,
    // /session/relaunch-app, /session/terminate-app, /session/launch-app
    // — every Rust Session*Request carries `sessionId` (camelCase). The
    // lifecycle routes additionally send args/env/waitForForegroundMs/
    // waitForInteractiveMs (XCUITest-specific launch injection); Android
    // accepts and ignores them. Missing/empty sessionId decodes to ""
    // and the handler emits the 400 bad_request envelope.
    fun decodeSessionId(payload: String): String =
        JSONObject(payload).optString("sessionId", "")

    data class PopupActionReq(val popupId: String, val buttonId: String)

    // Keys are the Rust contract (SystemPopupActionRequest, camelCase).
    // This read used snake_case for as long as the route existed, so the
    // real client always got a 500 and popup-button taps never worked on
    // Android.
    fun decodeSystemPopupAction(payload: String): PopupActionReq {
        val req = JSONObject(payload)
        return PopupActionReq(req.getString("popupId"), req.getString("buttonId"))
    }

    // ---- pure transforms ----

    fun normToPixel(n: Double, extent: Int): Int =
        (n * extent).toInt().coerceIn(0, extent - 1)

    data class SwipeQuad(val x1: Int, val y1: Int, val x2: Int, val y2: Int)

    // Maestro navigation convention (`SwipeDirection` enum docstring):
    // the wire "direction" names what content to SEE, not the finger
    // gesture direction. `down` = "navigate down" = "see below" =
    // content moves up = finger gestures up (start at y=70%, end at
    // y=30%). 30%-70% of the screen along the swipe axis; cross-axis
    // fixed at midline.
    fun swipeOnceCoords(direction: String, w: Int, h: Int): SwipeQuad? = when (direction) {
        // see above ← finger gestures down
        "up" -> SwipeQuad(w / 2, (h * 0.3).toInt(), w / 2, (h * 0.7).toInt())
        // see below ← finger gestures up
        "down" -> SwipeQuad(w / 2, (h * 0.7).toInt(), w / 2, (h * 0.3).toInt())
        // see left  ← finger gestures right
        "left" -> SwipeQuad((w * 0.3).toInt(), h / 2, (w * 0.7).toInt(), h / 2)
        // see right ← finger gestures left
        "right" -> SwipeQuad((w * 0.7).toInt(), h / 2, (w * 0.3).toInt(), h / 2)
        else -> null
    }

    // Android `input text` interprets unescaped spaces as separators.
    // UiAutomation.executeShellCommand does NOT run through `sh -c`; it
    // splits on whitespace + execs directly, so quote characters are
    // typed literally. Use bare `input text` + escape spaces to `%s`
    // (input cmd convention).
    fun escapeForInputText(text: String): String =
        text.replace("\\", "\\\\").replace(" ", "%s")

    fun inputTextCommand(text: String): String =
        "input text ${escapeForInputText(text)}"

    // the categories an app is started through, in the order tried: a
    // phone's launcher, then a TV's. No name is ever guessed: a guessed
    // `.MainActivity` started template apps and failed, unexplained, for
    // the rest
    val LAUNCHER_CATEGORIES: List<String> = listOf(
        "android.intent.category.LAUNCHER",
        "android.intent.category.LEANBACK_LAUNCHER",
    )

    /// The name `am start -n <pkg>/<this>` takes for [className], relative
    /// when the class lives under the package.
    fun launcherActivity(bundleId: String, className: String): String =
        if (className.startsWith("$bundleId.")) className.removePrefix(bundleId) else className

    fun noLauncherSaw(bundleId: String): String =
        "$bundleId has no LAUNCHER or LEANBACK_LAUNCHER activity, or is not installed"

    fun foregroundCommand(bundleId: String, activity: String): String =
        "am start --activity-single-top -n $bundleId/$activity"

    // /session/launch-app + /session/relaunch-app reuse the /foreground
    // entry-point resolution — same launch semantics, so the same
    // question about which activity to start.
    fun terminateAppCommand(bundleId: String): String =
        "am force-stop $bundleId"

    fun displayBody(width: Int, height: Int, pixelsPerPoint: Float): String =
        GestureWire.displayBody(width, height, pixelsPerPoint)

    fun healthBody(version: String): String =
        GestureWire.healthBody(version)

    fun tapAtNormCoordBody(
        ok: Boolean,
        displayWidth: Int,
        displayHeight: Int,
        x: Int,
        y: Int,
        landing: HitChain.Reading,
    ): String =
        GestureWire.tapAtNormCoordBody(ok, displayWidth, displayHeight, x, y, landing)

    fun decodeAimedBy(payload: String): HitChain.Reader =
        GestureWire.decodeAimedBy(payload)

    fun dragBody(ok: Boolean): String =
        GestureWire.dragBody(ok)

    fun pinchBody(ok: Boolean, plan: PinchGesture.Plan): String =
        GestureWire.pinchBody(ok, plan)

    fun mouseBody(ok: Boolean, kind: MouseGesture.Kind, injected: Boolean): String =
        GestureWire.mouseBody(ok, kind, injected)

    fun windowSizeBody(ok: Boolean, widthDp: Int, heightDp: Int, pkg: String): String =
        GestureWire.windowSizeBody(ok, widthDp, heightDp, pkg)

    fun windowBoundsBody(pkg: String, window: WindowResize.Box, display: WindowResize.Box): String =
        GestureWire.windowBoundsBody(pkg, window, display)

    fun swipeAtNormCoordBody(ok: Boolean, q: SwipeQuad): String =
        GestureWire.swipeAtNormCoordBody(ok, q)

    fun swipeOnceBody(ok: Boolean, direction: String, q: SwipeQuad): String =
        GestureWire.swipeOnceBody(ok, direction, q)

    fun probePresentBody(
        app: String,
        version: String,
        roots: Int,
        quietMs: Long,
        library: String? = null,
        sampleLateMs: Long? = null,
        framesPending: Boolean? = null,
    ): String =
        GestureWire.probePresentBody(app, version, roots, quietMs, library, sampleLateMs, framesPending)

    fun pressKeyBody(ok: Boolean, key: String, keyCode: Int): String =
        GestureWire.pressKeyBody(ok, key, keyCode)

    fun backBody(ok: Boolean, settledBy: String, saw: String, injected: Boolean): String =
        GestureWire.backBody(ok, settledBy, saw, injected)

    fun hideKeyboardBody(ok: Boolean, saw: String): String =
        GestureWire.hideKeyboardBody(ok, saw)

    fun statusOkBody(): String =
        GestureWire.statusOkBody()

    fun setOrientationBody(ok: Boolean, orientation: String, rotation: Int, saw: String? = null): String =
        GestureWire.setOrientationBody(ok, orientation, rotation, saw)

    fun tapByIdBody(
        ok: Boolean,
        id: String,
        path: String,
        sawNode: Boolean,
        sawActionClick: Boolean,
    ): String =
        GestureWire.tapByIdBody(ok, id, path, sawNode, sawActionClick)

    fun doubleTapBody(ok: Boolean, x: Int, y: Int, landing: HitChain.Reading): String =
        GestureWire.doubleTapBody(ok, x, y, landing)

    fun longPressBody(ok: Boolean, x: Int, y: Int, durationMs: Long, landing: HitChain.Reading): String =
        GestureWire.longPressBody(ok, x, y, durationMs, landing)

    fun inputTextBody(
        ok: Boolean,
        text: String,
        before: String,
        held: String,
        masked: Boolean,
        chunks: Int = 1,
        retyped: Int = 0,
        method: String = "type",
    ): String =
        GestureWire.inputTextBody(ok, text, before, held, masked, chunks, retyped, method)

    fun deleteKeysCommand(count: Int): String =
        SessionWire.deleteKeysCommand(count)

    fun clearTextBody(ok: Boolean, method: String, deletes: Int, held: Int): String =
        SessionWire.clearTextBody(ok, method, deletes, held)

    fun clearTextSpentBody(ok: Boolean, method: String, deletes: Int, saw: String): String =
        SessionWire.clearTextSpentBody(ok, method, deletes, saw)

    fun foregroundBody(ok: Boolean, bundleId: String, saw: String, error: String? = null): String =
        SessionWire.foregroundBody(ok, bundleId, saw, error)

    fun ocrFoundBody(left: Int, top: Int, right: Int, bottom: Int, imageWidth: Int, imageHeight: Int): String =
        SessionWire.ocrFoundBody(left, top, right, bottom, imageWidth, imageHeight)

    fun ocrNotFoundBody(): String =
        SessionWire.ocrNotFoundBody()

    fun popupsBody(popups: JSONArray): String =
        SessionWire.popupsBody(popups)

    fun popupActionBody(ok: Boolean, popupId: String, buttonId: String): String =
        SessionWire.popupActionBody(ok, popupId, buttonId)

    fun sessionOpenBody(sessionId: String, activatedOnce: Boolean, serverTimeMs: Long): String =
        SessionWire.sessionOpenBody(sessionId, activatedOnce, serverTimeMs)

    fun sessionCloseBody(): String =
        SessionWire.sessionCloseBody()

    fun sessionCloseAllBody(closed: Int): String =
        SessionWire.sessionCloseAllBody(closed)

    fun sessionRenewBody(activated: Boolean): String =
        SessionWire.sessionRenewBody(activated)

    fun sessionListBody(sessions: List<SessionTable.Entry>): String =
        SessionWire.sessionListBody(sessions)

    fun sessionLifecycleBody(ok: Boolean, wallMs: Long): String =
        SessionWire.sessionLifecycleBody(ok, wallMs)

    fun sessionRelaunchBody(ok: Boolean, wallMs: Long): String =
        SessionWire.sessionRelaunchBody(ok, wallMs)

    fun sessionNotFoundBody(reason: String): String =
        SessionWire.sessionNotFoundBody(reason)

    fun sessionBadRequestBody(reason: String): String =
        SessionWire.sessionBadRequestBody(reason)

    fun noFocusedFieldEnvelope(message: String, rows: List<WindowRules.Row>): String =
        SessionWire.noFocusedFieldEnvelope(message, rows)

    fun errorBody(kind: String, message: String): String =
        SessionWire.errorBody(kind, message)

    fun internalErrorBody(message: String, className: String): String =
        SessionWire.internalErrorBody(message, className)

    fun notImplementedBody(route: String, method: String): String =
        SessionWire.notImplementedBody(route, method)

    fun proxyFailedBody(message: String): String =
        SessionWire.proxyFailedBody(message)

    fun viewIdCandidates(shortId: String, targetPackage: String?): List<String> =
        FieldWire.viewIdCandidates(shortId, targetPackage)

    fun viewIdMatchKind(matched: String?, shortId: String, targetPackage: String?): String =
        FieldWire.viewIdMatchKind(matched, shortId, targetPackage)

    fun textLanded(
        before: String,
        after: String,
        dispatched: String,
        isPassword: Boolean,
    ): Boolean =
        FieldWire.textLanded(before, after, dispatched, isPassword)
}
