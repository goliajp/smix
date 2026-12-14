package dev.smix.runner

import android.view.KeyEvent
import android.view.accessibility.AccessibilityWindowInfo
import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse
import org.json.JSONObject

internal fun SmixHttpServer.serveHideKeyboard(): Response {
    // OK MEANS: outcome — the input-method window is gone, read
    // from the window list after the key rather than taken from the
    // key press's own boolean (6.5).
    // There is no first-class UiAutomator2 hide-keyboard, and the
    // closest thing is back. Back closes a keyboard when one is up
    // and closes whatever is in front when none is — so the comment
    // that used to sit here, claiming "no harm if no keyboard is
    // up", described an intent the code did not carry out. Measured
    // on emulator-5554: with nothing focused this answered ok:true
    // and sent the fixture app to the launcher.
    //
    // That matters beyond the surprise. iOS needs the dismissal (the
    // keyboard covers the button the next step taps) and maestro
    // treats it as a no-op when there is no keyboard, so a flow
    // written once for both platforms cannot be asked to know
    // whether a keyboard is up before saying "put it away". The
    // no-op is what makes the verb portable.
    //
    // An input-method window is the evidence, and it is the same
    // window list /windows already serves.
    // That one look is what the answer rests on, so it stayed only while
    // the route asks for no longer than a look.
    if (!keyboardIsUp()) return hideKeyboardAnswer(Poll.Held(false, stayed = StaysRule.HIDE_KEYBOARD_STAYS_MS == 0, left = 0))
    // The key's own answer is about the injection, not the outcome: a
    // consumer measured `pressBack()` answering false while the
    // keyboard came down, `{"ok":false}` with the IME gone from the
    // window list one call later. The outcome has its own evidence,
    // the same the no-op decision above uses. Ask it afterwards.
    val clock = routeClock("/hide-keyboard")
    input.key(KeyEvent.KEYCODE_BACK)
    val gone = clock.stage("keyboard-gone") { awaitKeyboardGone(clock.budget(KEYBOARD_GONE_MS)) }
    return hideKeyboardAnswer(gone)
}

/// The answer to what was read of the keyboard being up; `null` when the
/// route's limit let no look finish.
private fun hideKeyboardAnswer(up: Poll.Held<Boolean>?): Response {
    val gone = StaysRule.verdict(up) { if (it) "keyboard up" else "keyboard gone" }.ok
    val body = StaysRule.mark(JSONObject(RunnerWire.hideKeyboardBody(gone)), StaysRule.HIDE_KEYBOARD_STAYS_MS, up)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body.toString())
}

/// How many characters the field holds once the clear has had time
/// to reach it, watched rather than sampled.
///
/// A Compose field publishes to its accessibility node
/// asynchronously — the reason `awaitChunk` watches a fill. One read
/// straight after `ACTION_SET_TEXT` caught `compose_input` still
/// holding all fifteen characters it was being emptied of, and the
/// fill that followed was refused as "the clear did not happen"
/// (the behaviour gate's A10, emulator-5554, 2026-09-25). Returns as
/// soon as the field reads empty; otherwise what it held when the
/// budget ran out.
internal fun SmixHttpServer.awaitEmptied(focusPx: IntArray?, budgetMs: Long): Poll.Held<Int> {
    // The budget is the whole wait. Each look used to wait for focus on
    // a budget of its own — FOCUS_SETTLE_MS, 6 s since 2026-09-23 —
    // so with no field in focus this 2-second wait took 6, and a clear
    // on a screen with nothing to clear took 12 s to say so (measured
    // 2026-09-25; the e2e that asks gives it 10).
    return Poll.untilItStays(
        budgetMs,
        50,
        StaysRule.CLEAR_TEXT_STAYS_MS.toLong(),
        { left -> focusedTextLength(focusPx, left) },
        { it == 0 },
    )
}

/// How many characters the focused field holds, or -1 when no
/// focused editable node can be found to ask.
///
/// -1 is not zero: "the field is empty" and "I could not find the
/// field" are different answers, and only one of them means a clear
/// worked.
private fun SmixHttpServer.focusedTextLength(focusPx: IntArray?, budgetMs: Long): Int {
    val node = awaitEditableFocus(budgetMs, focusPx) ?: return -1
    return try {
        FieldText.held(node.text, node.isShowingHintText).length
    } finally {
        node.recycle()
    }
}

/// Wait for the input-method window to leave, up to a budget.
///
/// The dismissal is animated, so the window outlives the key press
/// by a frame or two; a single look straight afterwards can catch
/// it still there and call a working dismissal a failure. Same
/// shape as the text read-back next door — one instant cannot
/// answer a question about a transition.
private fun SmixHttpServer.awaitKeyboardGone(budgetMs: Long): Poll.Held<Boolean> =
    Poll.untilItStays(budgetMs, 50, StaysRule.HIDE_KEYBOARD_STAYS_MS.toLong(), { keyboardIsUp() }, { !it })

/// Is an input-method window on screen?
///
/// `TYPE_INPUT_METHOD` is what the IME's own window reports, so this
/// asks the same source /windows does rather than guessing from
/// focus — a focused text field with the keyboard dismissed is an
/// ordinary state, and it is exactly the one that used to send back
/// through to the app.
internal fun SmixHttpServer.keyboardIsUp(): Boolean =
    readWindowRows().any { it.type == AccessibilityWindowInfo.TYPE_INPUT_METHOD }

/// The window stack, as the decision on the other side reads it.
///
/// One walk for the three questions that ask about windows — is the
/// keyboard up, what is on the screen, and who is over the app in a
/// failure. They disagreed about nothing so far because two of them
/// did not exist yet.
internal fun SmixHttpServer.readWindowRows(): List<WindowRules.Row> =
    instrumentation.automation.windows.map { w ->
        val root = w.root
        val pkg = root?.packageName?.toString()
        root?.recycle()
        WindowRules.Row(w.type, pkg, w.layer, w.isActive || w.isFocused)
    }

/// Which package the caller is driving, when the caller said.
///
/// The `App-Bundle-Id` header every smix request already carries,
/// or `?app=<pkg>` for a caller holding nothing but curl.
///
/// **Nothing is guessed when neither is given.** The first version
/// of this fell back to "the focused application window", and the
/// permission dialog — the very thing this route exists to report —
/// is a focused application window, so it was taken for the app
/// under test and reported as nothing at all. A caller who did not
/// say which app they are driving gets every window that took the
/// focus and carries buttons, their own dialogs included; the doc
/// says so.
internal fun SmixHttpServer.appUnderTest(session: IHTTPSession): String? =
    session.headers["app-bundle-id"]?.takeIf { it.isNotEmpty() }
        ?: session.parameters["app"]?.firstOrNull()?.takeIf { it.isNotEmpty() }

/// Which package the probe routes ask, including when nobody said.
///
/// Separate from [appUnderTest] on purpose, and the difference is
/// what each is for. That one feeds `/system-popups`, where a guess
/// makes a dialog classify itself as the app it covers and the
/// route reports nothing — so it never guesses. Asking the wrong
/// package for a probe only answers `present:false`, the same
/// answer as asking about nothing, so here the focused window is
/// allowed to speak. The rule itself is in [ProbeTarget].
internal fun SmixHttpServer.probeTarget(session: IHTTPSession): String? =
    ProbeTarget.pick(::readWindowRows, appUnderTest(session))
