package dev.smix.runner

import android.os.Build
import android.view.accessibility.AccessibilityNodeInfo
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.Response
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
/// A field goes empty by select all and Delete where it can, which leaves
/// the keyboard's input session as it was; see [ClearLoop]. Else by
/// `ACTION_SET_TEXT`, exact and length-independent, which is what
/// `UiObject2.clear()` uses underneath. A field that refuses it
/// is cleared by delete keys, and the answer says which path ran so the
/// caller knows whether it is exact. Delete keys go to whatever holds
/// the focus, so with no focused field nothing is sent.
internal fun SmixHttpServer.serveClearText(session: IHTTPSession): Response {
    // OK MEANS: outcome — the field is empty afterwards, and
    // `method` says by which of the routes it was emptied.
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
    // Nothing to clear, and clearing anyway can cost the text that
    // follows. A TextView answers a set of its text by starting its input
    // again: the app counts a new session at once, and the keyboard hears
    // of it as a message to its main thread. One that has just started is
    // busy (Gboard on API 36 took up to 270 ms), and until it hears it
    // sends typed keys on the old session, which the app drops.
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
        { clearKeys(focused, clock, req.setFirst) },
        { keys ->
            clearOnce(focused, clock, keys, ClearLoop.deleteKeys(req.setFirst, FALLBACK_DELETE_COUNT)).also {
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

/// The keys of a clear, for a field that is cleared by them.
private fun SmixHttpServer.clearKeys(focused: AccessibilityNodeInfo, clock: RouteClock, setFirst: Boolean): ClearLoop.Keys? {
    if (!SelectedText.byKeys(setFirst, Build.VERSION.SDK_INT, if (focused.refresh()) focused.availableExtraData else null)) return null
    fun shown() = if (focused.refresh()) {
        SelectedText.of(focused.text, focused.isShowingHintText, focused.textSelectionStart, focused.textSelectionEnd)
    } else {
        null
    }
    var selected: SelectedText.Shown? = null
    return ClearLoop.Keys(
        // the window list is answered from a cache until an event says it
        // changed, so it is emptied for each question
        windowTakesKeys = {
            clearedForWalk(instrumentation.automation) &&
                instrumentation.automation.windows.any { it.id == focused.windowId && it.isFocused }
        },
        selectAll = {
            clock.stage("select") { input.key(KeyMap.A, KeyMap.CTRL) }
            selected = shown()
            selected?.whole == true
        },
        delete = {
            clock.stage("delete") { input.key(KeyMap.DEL) }
            SelectedText.untouched(selected, shown())
        },
    )
}

/// One clear: by [keys] when given, else `ACTION_SET_TEXT`, or
/// up to [total] delete keys for a field that refuses it.
/// The delete keys go in batches, each only while the route's limit lasts — one
/// shell command of sixty-four keys has no bound on a loaded emulator,
/// and it was the one stage this route could not stop — and a run of
/// them stops once it has taken DELETE_KEYS_MS.
private fun SmixHttpServer.clearOnce(focused: AccessibilityNodeInfo, clock: RouteClock, keys: ClearLoop.Keys?, total: Int): ClearLoop.Once {
    val args = android.os.Bundle()
    args.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, "")
    val run by lazy { RouteClock(RouteLimits.DELETE_KEYS_MS) }
    return ClearLoop.clearOnce(
        total,
        DELETE_BATCH,
        holdsFocus = { focused.refresh() && focused.isFocused },
        set = {
            (focused.isEditable || focused.canTakeText()) &&
                clock.stage("set-text") { focused.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args) } == true
        },
        delete = { n -> clock.stage("delete-keys") { runShellCommand(RunnerWire.deleteKeysCommand(n)) } != null },
        inTime = { run.leftMs() > 0 },
        keys = keys,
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
