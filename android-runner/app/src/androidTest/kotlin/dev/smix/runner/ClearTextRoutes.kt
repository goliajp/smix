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
/// what `UiObject2.clear()` uses underneath. A field that refuses it
/// is cleared by delete keys, and the answer says which path ran so the
/// caller knows whether it is exact. Delete keys go to whatever holds
/// the focus, so with no focused field nothing is sent.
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
        FocusInTarget.next(awaitEditableFocus(clock.budget(focusBound), focusPx, req.tapped, fieldNote = req.fieldNote))
    }
    // Nothing is sent, not even delete keys, unless the focus was judged to
    // be in the field, or a focused field was found for a caller that named none.
    return AfterFocus.clear(
        next,
        ::focusNotInTarget,
        { answered(AfterFocus.nothingToClear(focusBound, readWindowRows(), appUnderTest(session))) },
        { answered(TypedWire.Answer(200, RunnerWire.clearTextSpentBody(false, "none", 0, clock.saw()))) },
    ) { clearField(req, it, focusPx, clock) }
}

/// Empty the field the focus was judged to be in, and read what is left.
private fun SmixHttpServer.clearField(
    req: TypedRequest.ClearText,
    field: FocusInTarget.Next.GoOn<AccessibilityNodeInfo>,
    focusPx: IntArray?,
    clock: RouteClock,
): Response {
    val focused = field.node
    val before = FieldText.held(focused.text, focused.isShowingHintText)
    val masked = focused.isPassword
    // Nothing to clear, and clearing anyway costs the text that
    // follows: setting a field's text makes the keyboard restart
    // its input session, and while a keyboard that has just started
    // (Gboard on API 36, measured 2026-09-29) does that, the first
    // key events typed after it are lost — `cold1-first` arrived as
    // `old1-first` in 2 of 5 fills that cleared first, 0 of 5 that
    // did not.
    val alreadyEmpty = focused.isEditable && before.isEmpty()
    var method = "already-empty"
    var deletes = 0
    var firstEnded: Long? = null
    val ended = ClearLoop.clearSequence(
        alreadyEmpty,
        req.clearBoundMs,
        TypedVerdict.READ_INTERVAL_MS,
        {
            val since = android.os.SystemClock.elapsedRealtime() - (firstEnded ?: android.os.SystemClock.elapsedRealtime())
            clock.stage("readback") { clearedText(field, focusPx, req.tapped, clock.budget(maxOf(req.clearBoundMs - since, 0L))) }
        },
        {
            clearOnce(focused, clock).also {
                if (it.counts > 0 || firstEnded == null) method = it.method
                deletes += it.deletes
                if (firstEnded == null) firstEnded = android.os.SystemClock.elapsedRealtime()
            }
        },
    )
    val rect = clearedRect(focused)
    fieldNotes.afterClear(req.fieldNote, focused)
    focused.recycle()
    val body = if (clock.spent) {
        RunnerWire.clearTextSpentBody(false, method, deletes, clock.saw(), rect)
    } else {
        SessionWire.clearTextBody(method, deletes, before, ended.last, ended.clears, masked, req.secret, field.judged, ended.focusLeft, rect)
    }
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

/// Where the field that was cleared is now, or null when it could not be read again or has no area.
private fun SmixHttpServer.clearedRect(cleared: AccessibilityNodeInfo): List<Double>? {
    val r = android.graphics.Rect()
    val frame = if (cleared.refresh()) {
        cleared.getBoundsInScreen(r)
        listOf(r.left, r.top, r.right, r.bottom)
    } else {
        null
    }
    val (w, h) = displaySize()
    return SessionWire.clearedRect(frame, w, h)
}

/// One clear: `ACTION_SET_TEXT`, or delete keys for a field that refuses it.
/// The keys go in batches, each only while the route's limit lasts — one
/// shell command of sixty-four keys has no bound on a loaded emulator,
/// and it was the one stage this route could not stop — and a run of
/// them stops once it has taken DELETE_KEYS_MS.
private fun SmixHttpServer.clearOnce(focused: AccessibilityNodeInfo, clock: RouteClock): ClearLoop.Once {
    val args = android.os.Bundle()
    args.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, "")
    val run by lazy { RouteClock(RouteLimits.DELETE_KEYS_MS) }
    return ClearLoop.clearOnce(
        FALLBACK_DELETE_COUNT,
        DELETE_BATCH,
        holdsFocus = { focused.refresh() && focused.isFocused },
        set = {
            (focused.isEditable || focused.canTakeText()) &&
                clock.stage("set-text") { focused.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args) } == true
        },
        delete = { n -> clock.stage("delete-keys") { runShellCommand(RunnerWire.deleteKeysCommand(n)) } != null },
        inTime = { run.leftMs() > 0 },
    )
}

/// What the field of [cleared] holds, or null when the focus is not in it.
/// That field was judged by the look that went on with it, so finding it
/// again is enough: the clear may have moved it since.
///
/// Null is not empty: "the field is empty" and "I could not find the
/// field" are different answers, and only one of them means a clear
/// worked.
private fun SmixHttpServer.clearedText(
    cleared: FocusInTarget.Next.GoOn<AccessibilityNodeInfo>,
    focusPx: IntArray?,
    tapped: FocusInTarget.Tapped?,
    budgetMs: Long,
): String? {
    val found = awaitEditableFocus(budgetMs, focusPx, tapped, cleared).last.node
    return try {
        ClearLoop.readBack(cleared.node, found) { FieldText.held(it.text, it.isShowingHintText) }
    } finally {
        found?.recycle()
    }
}
