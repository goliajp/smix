package dev.smix.runner

import org.json.JSONArray
import org.json.JSONObject

internal object SessionWire {
    // `input keyevent` takes any number of keycodes in one invocation,
    // so a fallback clear costs one shell exec rather than one per
    // character. 67 is KEYCODE_DEL.
    fun deleteKeysCommand(count: Int): String =
        "input keyevent" + " 67".repeat(maxOf(count, 1))

    // `method` says how the field was emptied, because the ways are not
    // equally trustworthy: `select-delete` and `set-text` take all the
    // text at once, `key-events` deletes a
    // bounded number of characters and can leave a longer field
    // partly filled. A caller that cannot tell them apart cannot know
    // which it got.
    // `ok` is whether the field is empty when the route looks again,
    // not whether the clear was attempted. The two used to be the same
    // answer here, and the fallback path attempts fifty deletes with
    // nothing checking what they did.
    // What the field still holds is `remainsText`, sent only for a field
    // that does not mask and a caller that declared no secret. A clear
    // that lost its field has no `held`: `focus_left` when it stopped for
    // a focus that left, `field_left` when the field could not be read back.
    // `clearedRect` is where the field is once the clear is over, as
    // `focusRect` says it, since emptying a field can move it; left out when
    // that is not known.
    fun clearTextBody(
        method: String,
        deletes: Int,
        before: String,
        last: String?,
        clears: Int,
        masked: Boolean,
        secret: Boolean,
        judged: String?,
        focusLeft: Boolean,
        clearedRect: List<Double>? = null,
    ): String {
        val held = last?.length ?: -1
        val ok = held == 0
        val obj = JSONObject()
            .put("ok", ok)
            .put("method", method)
            .put("deletes", deletes)
            .put("masked", masked)
            .put("beforeLength", before.length)
            .put("clears", clears)
            .putOpt("focusJudged", judged)
            .putOpt("clearedRect", clearedRect?.let(::JSONArray))
        val sent = "after $clears clear(s) and $deletes delete key(s)"
        when {
            focusLeft -> obj.put("status", "focus_left")
                .put("saw", "the field no longer held the focus $sent, and nothing more was sent")
            ok -> obj.put("status", "ok").put("held", held).put("readOnce", true)
            held < 0 -> obj.put("status", "field_left")
                .put("saw", "the field could not be read back with the focus in it $sent")
            else -> {
                obj.put("status", "field_not_empty").put("error", "field_not_empty").put("held", held).put("remainsLength", held)
                if (!masked && !secret) obj.put("remainsText", last)
                obj.put("saw", "the field held ${before.length} character(s) and still held $held after $clears clear(s)")
            }
        }
        return obj.toString()
    }

    /// `[left, top, right, bottom]` in pixels as shares of the display,
    /// `[x, y, w, h]`; null for a frame not read and one with no area.
    fun clearedRect(frame: List<Int>?, width: Int, height: Int): List<Double>? {
        val (l, t, r, b) = frame ?: return null
        if (r <= l || b <= t) return null
        return listOf(l.toDouble() / width, t.toDouble() / height, (r - l).toDouble() / width, (b - t).toDouble() / height)
    }

    // No field was found to clear, so nothing was sent: `held` is -1, a
    // count of a field that was not there.
    fun noFieldToClearBody(saw: String): String = JSONObject()
        .put("ok", false)
        .put("status", "no_focused_field")
        .put("deletes", 0)
        .put("clears", 0)
        .put("held", -1)
        .put("saw", saw)
        .toString()

    /// The route's own limit ran out before it could read the field back.
    /// Not a field with text left in it and not a field it could not find:
    /// `saw` says which stage it stopped before and what each one took.
    fun clearTextSpentBody(ok: Boolean, method: String, deletes: Int, saw: String, clearedRect: List<Double>? = null): String = JSONObject()
        .put("ok", ok)
        .put("status", "route_limit_spent")
        .putOpt("clearedRect", clearedRect?.let(::JSONArray))
        .put("method", method)
        .put("deletes", deletes)
        .put("saw", saw)
        .toString()

    fun foregroundBody(ok: Boolean, bundleId: String, saw: String, error: String? = null): String = JSONObject()
        .put("ok", ok)
        .put("status", if (ok) "ok" else "not_in_foreground")
        .put("error", error ?: JSONObject.NULL)
        .put("bundleId", bundleId)
        .put("saw", saw)
        .toString()

    // Wire shape matches iOS swift /find-text-by-ocr response:
    // {found: false}, {found: true, frame: [nx, ny, w, h]}, or
    // {found: true, places: [[…], …]} for a text read in several places.
    // Each place is [left, top, right, bottom] in the image's pixels.
    fun ocrBody(places: List<IntArray>, imageWidth: Int, imageHeight: Int): String {
        val frames = places.map { (left, top, right, bottom) ->
            JSONArray()
                .put(left.toDouble() / imageWidth)
                .put(top.toDouble() / imageHeight)
                .put((right - left).toDouble() / imageWidth)
                .put((bottom - top).toDouble() / imageHeight)
        }
        val body = JSONObject().put("found", frames.isNotEmpty())
        when (frames.size) {
            0 -> {}
            1 -> body.put("frame", frames[0])
            else -> body.put("places", JSONArray(frames))
        }
        return body.toString()
    }

    fun popupsBody(popups: JSONArray): String =
        JSONObject().put("popups", popups).toString()

    fun popupActionBody(ok: Boolean, popupId: String, buttonId: String): String = JSONObject()
        .put("ok", ok)
        .put("popupId", popupId)
        .put("buttonId", buttonId)
        .toString()

    // ---- /session/* response encode ----
    //
    // Key names lock to the Rust smix-runner-wire structs
    // (SessionOpenResponse / SessionCloseResponse /
    // SessionCloseAllResponse / SessionRenewActivationResponse /
    // SessionListResponse+SessionSummary / SessionAppLifecycleResponse /
    // SessionRelaunchAppResponse — all camelCase), same contract the iOS
    // SessionRoute emitters are gated against in SessionRouteTests.

    // `ok` is not in the Rust SessionOpenResponse (serde ignores it);
    // kept for shell-probe symmetry with the other Android bodies.
    fun sessionOpenBody(sessionId: String, activatedOnce: Boolean, serverTimeMs: Long): String =
        JSONObject()
            .put("ok", true)
            .put("sessionId", sessionId)
            .put("activatedOnce", activatedOnce)
            .put("serverTimeMs", serverTimeMs)
            .toString()

    // Idempotent — closing an unknown/already-closed session is
    // `ok:true`, per the SessionCloseRequest contract. NOT the
    // not-found envelope (that's renew/lifecycle/relaunch only).
    fun sessionCloseBody(): String = JSONObject().put("ok", true).toString()

    fun sessionCloseAllBody(closed: Int): String = JSONObject()
        .put("ok", true)
        .put("closed", closed)
        .toString()

    fun sessionRenewBody(activated: Boolean): String = JSONObject()
        .put("ok", true)
        .put("activated", activated)
        .toString()

    fun sessionListBody(sessions: List<SessionTable.Entry>): String {
        val arr = JSONArray()
        for (e in sessions) {
            arr.put(
                JSONObject()
                    .put("sessionId", e.sessionId)
                    .put("bundleId", e.bundleId)
                    .put("openedAtMs", e.openedAtMs)
                    .put("lastActivatedAtMs", e.lastActivatedAtMs)
                    // Interactive-probe is XCUITest-side machinery the
                    // Android runner doesn't implement; empty array is
                    // the contract-legal "no sample" value.
                    .put("interactiveNamedIds", JSONArray()),
            )
        }
        return JSONObject().put("sessions", arr).toString()
    }

    // /session/terminate-app + /session/launch-app. waitedMs /
    // terminalState / terminatedCooperatively / reachedInteractive are
    // XCUIApplication.state semantics with no `am` equivalent — emitted
    // as their Rust serde-default values for byte-shape parity with the
    // iOS appLifecycleResponse.
    fun sessionLifecycleBody(ok: Boolean, wallMs: Long): String = JSONObject()
        .put("ok", ok)
        .put("wallMs", wallMs)
        .put("waitedMs", 0)
        .put("terminalState", 0)
        .put("terminatedCooperatively", false)
        .put("reachedInteractive", false)
        .put("interactiveNamedIds", JSONArray())
        .toString()

    fun sessionRelaunchBody(ok: Boolean, wallMs: Long): String = JSONObject()
        .put("ok", ok)
        .put("wallMs", wallMs)
        .toString()

    // 404/400 envelopes — same shape the iOS SessionRoute.notFound /
    // .badRequest emit: {"ok":false,"error":kind,"reason":reason}.
    fun sessionNotFoundBody(reason: String): String = JSONObject()
        .put("ok", false)
        .put("error", "not_found")
        .put("reason", reason)
        .toString()

    fun sessionBadRequestBody(reason: String): String = JSONObject()
        .put("ok", false)
        .put("error", "bad_request")
        .put("reason", reason)
        .toString()

    /// `no_focused_field`, with the window stack that explains it.
    ///
    /// The sentence is for the reader and `windows` is for a machine,
    /// and they come from one walk so they cannot disagree.
    ///
    /// Not named `…Body`: in this file that suffix means the answer a
    /// route decided, and `an-act-route-says-what-ok-means` requires
    /// every one of them to carry an `ok` the handler computed. This is
    /// a refusal envelope, the shape `errorBody` already has, and it
    /// carries no `ok` because nothing was done.
    fun noFocusedFieldEnvelope(message: String, rows: List<WindowRules.Row>): String {
        val arr = JSONArray()
        for (r in rows) {
            arr.put(
                JSONObject()
                    .put("package", r.pkg ?: JSONObject.NULL)
                    .put("type", r.type)
                    .put("kind", WindowRules.kindOf(r.type))
                    .put("layer", r.layer),
            )
        }
        return JSONObject()
            .put("error", "no_focused_field")
            .put("message", message)
            .put("windows", arr)
            .toString()
    }

    fun errorBody(kind: String, message: String): String = errorBody(kind, message, JSONObject())

    /** [extra]'s keys beside `error` and `message`. */
    fun errorBody(kind: String, message: String, extra: JSONObject): String = extra
        .put("error", kind)
        .put("message", message)
        .toString()

    fun internalErrorBody(message: String, className: String): String = JSONObject()
        .put("error", "internal_error")
        .put("message", message)
        .put("class", className)
        .toString()

    fun notImplementedBody(route: String, method: String): String = JSONObject()
        .put("error", "not_implemented")
        .put("route", route)
        .put("method", method)
        .toString()

    fun proxyFailedBody(message: String): String = JSONObject()
        .put("error", "proxy_failed")
        .put("message", message)
        .put("hint", "ensure the app's WebViewEvalServer is up on :28081")
        .toString()
}
