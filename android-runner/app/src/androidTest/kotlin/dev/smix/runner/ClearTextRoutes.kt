package dev.smix.runner

import android.view.accessibility.AccessibilityNodeInfo
import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse
import org.json.JSONObject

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
    val focusPx = focusRectPx(RunnerWire.decodeClearText(readBodyString(session)))
    val clock = routeClock("/clear-text")
    val focused = clock.stage("focus") { awaitEditableFocus(clock.budget(FOCUS_SETTLE_MS), focusPx) }
    if (focused != null && focused.isEditable &&
        FieldText.held(focused.text, focused.isShowingHintText).isEmpty()
    ) {
        // Nothing to clear, and clearing anyway costs the text that
        // follows: setting a field's text makes the keyboard restart
        // its input session, and while a keyboard that has just started
        // (Gboard on API 36, measured 2026-09-29) does that, the first
        // key events typed after it are lost — `cold1-first` arrived as
        // `old1-first` in 2 of 5 fills that cleared first, 0 of 5 that
        // did not.
        focused.recycle()
        return clearTextAnswer(clock, focusPx, "already-empty", 0)
    }
    if (focused != null && focused.isEditable) {
        val args = android.os.Bundle()
        args.putCharSequence(
            android.view.accessibility.AccessibilityNodeInfo
                .ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE,
            "",
        )
        val ok = clock.stage("set-text") {
            focused.performAction(
                android.view.accessibility.AccessibilityNodeInfo.ACTION_SET_TEXT,
                args,
            )
        } == true
        focused.recycle()
        if (ok) return clearTextAnswer(clock, focusPx, "set-text", 0)
    } else {
        focused?.recycle()
    }
    // Sent in batches, each only while the route's limit lasts: one
    // shell command of sixty-four keys has no bound on a loaded
    // emulator, and it was the one stage this route could not stop.
    var deletes = 0
    while (deletes < FALLBACK_DELETE_COUNT) {
        val batch = minOf(DELETE_BATCH, FALLBACK_DELETE_COUNT - deletes)
        clock.stage("delete-keys") { runShellCommand(RunnerWire.deleteKeysCommand(batch)) } ?: break
        deletes += batch
    }
    return clearTextAnswer(clock, focusPx, "key-events", deletes)
}

/// Read the field back and answer — or say where the route's limit
/// ran out. Fifty-odd delete keys with nothing checking what they
/// did was once the whole of the key-event path's evidence; the field
/// itself can say.
private fun SmixHttpServer.clearTextAnswer(clock: RouteClock, focusPx: IntArray?, method: String, deletes: Int): Response {
    val held = clock.stage("readback") { awaitEmptied(focusPx, clock.budget(TEXT_LAND_MS)) }
    val body = if (held == null) {
        RunnerWire.clearTextSpentBody(false, method, deletes, clock.saw())
    } else {
        val verdict = StaysRule.verdict(held) { "$it character(s)" }
        RunnerWire.clearTextBody(verdict.ok, method, deletes, held.last)
    }
    val marked = StaysRule.mark(JSONObject(body), StaysRule.CLEAR_TEXT_STAYS_MS, held)
    return newFixedLengthResponse(Response.Status.OK, "application/json", marked.toString())
}
