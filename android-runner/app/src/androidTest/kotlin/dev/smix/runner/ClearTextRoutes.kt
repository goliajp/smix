package dev.smix.runner

import android.view.accessibility.AccessibilityNodeInfo
import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

/// Empty the focused field in one request.
///
/// The host used to do this by posting `/press-key DELETE` fifty
/// times — fifty sequential round trips over the adb forward, on
/// every fill once fill started clearing first. Worse than slow:
/// fifty deletes do not empty a field holding more than fifty
/// characters, so the text that followed landed after the
/// remainder and the caller was told it had replaced the value.
///
/// `ACTION_SET_TEXT` is exact and length-independent, and it is
/// what `UiObject2.clear()` uses underneath. When no focused
/// editable node answers — a field the accessibility tree cannot
/// address is exactly the case the key-event path exists for —
/// fall back to delete keys, still in one shell exec, and say
/// which path ran so the caller knows whether the answer is exact.
internal fun SmixHttpServer.serveClearText(session: IHTTPSession): Response {
    // OK MEANS: outcome — the field is empty afterwards, and
    // `method` says by which of the two routes it was emptied.
    // The clear that precedes a fill needs the same target as the
    // typing. Without it a fill naming one field empties whichever
    // field happened to hold focus — measured on emulator-5554,
    // compose_password went from ten characters to none while the
    // caller had named compose_input.
    val req = when (val d = TypedRequest.decoded(readBodyString(session), RunnerWire::decodeClearText)) {
        is TypedRequest.Decoded.Ok -> d.req
        is TypedRequest.Decoded.BadRequest -> return newFixedLengthResponse(Response.Status.BAD_REQUEST, "application/json", d.body)
    }
    val focusPx = focusRectPx(req.focusIn)
    val clock = routeClock("/clear-text")
    val focusBound = req.focusBoundMs ?: RouteLimits.FOCUS_SETTLE_MS
    val next = clock.stage("focus") {
        FocusInTarget.next(awaitEditableFocus(clock.budget(focusBound), focusPx, req.tapped))
    }
    // Nothing is cleared, not even by delete keys, in a field the focus
    // was seen to be outside what was tapped.
    return AfterFocus.clear(next, ::focusNotInTarget) { clearField(req, it, focusPx, clock) }
}

/// Empty [field], or with none the focused field by delete keys, and read what is left.
private fun SmixHttpServer.clearField(
    req: TypedRequest.ClearText,
    field: FocusInTarget.Next.GoOn<AccessibilityNodeInfo>?,
    focusPx: IntArray?,
    clock: RouteClock,
): Response {
    val focused = field?.node
    val judged = field?.judged
    val before = focused?.let { FieldText.held(it.text, it.isShowingHintText) }
    val masked = focused?.isPassword ?: false
    // Nothing to clear, and clearing anyway costs the text that
    // follows: setting a field's text makes the keyboard restart
    // its input session, and while a keyboard that has just started
    // (Gboard on API 36, measured 2026-09-29) does that, the first
    // key events typed after it are lost — `cold1-first` arrived as
    // `old1-first` in 2 of 5 fills that cleared first, 0 of 5 that
    // did not.
    val alreadyEmpty = focused != null && focused.isEditable && before.isNullOrEmpty()
    var method = "already-empty"
    var deletes = 0
    var firstEnded: Long? = null
    val ended = ClearLoop.clearSequence(
        alreadyEmpty,
        req.clearBoundMs,
        TypedVerdict.READ_INTERVAL_MS,
        {
            val since = android.os.SystemClock.elapsedRealtime() - (firstEnded ?: android.os.SystemClock.elapsedRealtime())
            clock.stage("readback") { focusedText(focusPx, req.tapped, clock.budget(maxOf(req.clearBoundMs - since, 0L))) }
        },
        {
            val (m, d) = clearOnce(focused, clock)
            method = m
            deletes += d
            if (firstEnded == null) firstEnded = android.os.SystemClock.elapsedRealtime()
        },
    )
    focused?.recycle()
    val body = if (clock.spent) {
        RunnerWire.clearTextSpentBody(false, method, deletes, clock.saw())
    } else {
        SessionWire.clearTextBody(method, deletes, before, ended.last, ended.clears, masked, req.secret, judged)
    }
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

/// One clear: `ACTION_SET_TEXT` on an editable node, else delete keys.
/// The keys go in batches, each only while the route's limit lasts — one
/// shell command of sixty-four keys has no bound on a loaded emulator,
/// and it was the one stage this route could not stop — and a run of
/// them stops once it has taken DELETE_KEYS_MS.
private fun SmixHttpServer.clearOnce(focused: AccessibilityNodeInfo?, clock: RouteClock): Pair<String, Int> {
    if (focused != null && focused.isEditable) {
        focused.refresh()
        val args = android.os.Bundle()
        args.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, "")
        val ok = clock.stage("set-text") { focused.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args) } == true
        if (ok) return "set-text" to 0
    }
    val run = RouteClock(RouteLimits.DELETE_KEYS_MS)
    var deletes = 0
    while (deletes < FALLBACK_DELETE_COUNT && run.leftMs() > 0) {
        val batch = minOf(DELETE_BATCH, FALLBACK_DELETE_COUNT - deletes)
        clock.stage("delete-keys") { runShellCommand(RunnerWire.deleteKeysCommand(batch)) } ?: break
        deletes += batch
    }
    return "key-events" to deletes
}
