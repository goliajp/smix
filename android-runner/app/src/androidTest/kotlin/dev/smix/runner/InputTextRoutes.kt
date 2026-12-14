package dev.smix.runner

import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse
import org.json.JSONObject

internal fun SmixHttpServer.serveInputText(session: IHTTPSession): Response {
    // OK MEANS: outcome — the characters are in the field, read
    // back from the node afterwards (v6.4). `input text` cannot
    // report a miss, so the node saying so is the only evidence
    // there is.
    val req = try {
        RunnerWire.decodeInputText(readBodyString(session))
    } catch (e: IllegalArgumentException) {
        return errorJson(Response.Status.BAD_REQUEST, "bad_request", e.message ?: "bad input-text request")
    }
    val rawMode = session.headers["input-dispatch-mode"]
    val mode = InputDispatch.parse(rawMode)
        ?: return errorJson(Response.Status.BAD_REQUEST, "bad_request", InputDispatch.unknown(rawMode ?: ""))
    InputDispatch.refusal(mode, req.setText, TextEntry.typable(req.text))?.let {
        return errorJson(Response.Status.BAD_REQUEST, "bad_request", it)
    }
    val started = android.os.SystemClock.elapsedRealtime()
    val text = req.text
    val focusPx = focusRectPx(req.focusIn)
    // `input text` types into whichever field is focused and says
    // nothing about whether one was, so the focused node is found first.
    //
    // Waiting for the focus rather than sampling once: the caller
    // taps to focus immediately before, and an IME that has not
    // finished coming up has no focused editable node yet. That gap
    // is the whole defect — the second fill on a screen always
    // worked because by then the keyboard was already open.
    val focused = awaitEditableFocus(FOCUS_SETTLE_MS, focusPx)
    if (focused == null) {
        // Who is over the app, in the failure that it caused.
        //
        // A consumer lost six seconds and a screenshot to this: their
        // keyboard had opened its own promotion dialog over the field,
        // and every word of this message was about focus. The walk was
        // already being done next door for `keyboardIsUp`.
        val rows = readWindowRows()
        val above = WindowRules.windowStackSentence(rows, appUnderTest(session))
        return newFixedLengthResponse(
            Response.Status.INTERNAL_ERROR,
            "application/json",
            RunnerWire.noFocusedFieldEnvelope(
                "input-text: no editable field had focus after " +
                    "${FOCUS_SETTLE_MS}ms. `input text` types into the focused " +
                    "field and there was none, so the characters would have " +
                    "gone nowhere while this reported success." +
                    if (above.isEmpty()) "" else " $above",
                rows,
            ),
        )
    }

    val before = FieldText.held(focused.text, focused.isShowingHintText)
    // The node says whether it masks. Nothing here guesses it from
    // the text: `aaaa` is four of the same character and is not a
    // mask, and a guess would quietly stop checking content for
    // anyone whose password repeats one.
    val masked = focused.isPassword
    // Name the field. "The focused field holds 0" was a claim about
    // a node the reader could not identify, and the node it meant
    // was not always the one they had asked for — a walk over every
    // window returns the first focused editable node, and while an
    // IME is up that need not be the app's.
    val whichField = focused.viewIdResourceName
        ?: focused.className?.toString()
        ?: "an unnamed node"
    val fieldPackage = focused.packageName?.toString()
    // Set rather than typed when asked, or when `input text` cannot
    // type the text. Never as a second try after typing: what typing
    // left in the field is the caller's to see, not to have replaced.
    if (req.setText || !TextEntry.typable(text)) {
        val value = TextEntry.target(before, text, masked)
            ?: return errorJson(
                Response.Status.INTERNAL_ERROR,
                "text_not_typable",
                TextEntry.maskedRefusal(whichField, asked = req.setText),
            )
        val took = TextEntry.set(focused, value)
        val readHeld = awaitChunk(focused, before, text, masked, TEXT_LAND_MS).also { focused.recycle() }
        val read = readHeld.last
        if (TextEntry.leftAfterSet(took, read.present)) {
            return newFixedLengthResponse(Response.Status.OK, "application/json", ChunkedInput.leftWithEverythingBody(text, before, read.text, masked, 1, "setText"))
        }
        val held = read.text
        if (!took || !landedAndStayed(readHeld, RunnerWire.textLanded(before, held, text, masked))) {
            return errorJson(
                Response.Status.INTERNAL_ERROR,
                "text_did_not_land",
                TextEntry.setDidNotLand(whichField, took, before, held, masked) +
                    ChunkedInput.focusNow(fieldPackage, focusedWindowPackage()),
            )
        }
        return inputTextAnswer(RunnerWire.inputTextBody(true, text, before, held, masked, method = "setText"), readHeld)
    }
    // In chunks, each read back before the next. One `input text` of
    // 120 characters came back short under load (2 of 10 whole at load
    // 11–15) while 64 held every time; a chunk read back on its own can
    // also tell a dropped tail, which typing its missing part repairs,
    // from anything else, which typing more cannot.
    var lastRead: Poll.Held<ChunkedInput.Reading>? = null
    val result = ChunkedInput.typeInChunks(
        text,
        before,
        masked,
        ChunkedInput.INPUT_CHUNK_POINTS,
        ChunkedInput.INPUT_CHUNK_RETYPES,
        // A chunk is not begun unless its read-back fits in what is left:
        // past the budget there is then only the chunk's `input text`
        // and the one look its poll may begin at the end, which the
        // host's table allows for.
        { req.budgetMs?.let { android.os.SystemClock.elapsedRealtime() - started + TEXT_LAND_MS > it } ?: false },
    ) { erase, sent, base, chunk ->
        // the last chunk's read is the one the answer rests on
        // No `waitForIdle` here: `awaitChunk` polls until the chunk has
        // landed, and the idle wait spent 0.5–0.9 s of every chunk
        // (measured, 2026-09-27) before a read that did not need it.
        if (erase > 0) runShellCommand(RunnerWire.deleteKeysCommand(erase))
        runShellCommand(RunnerWire.inputTextCommand(sent))
        awaitChunk(focused, base, chunk, masked, TEXT_LAND_MS).also { lastRead = it }.last
    }
    focused.recycle()
    val done = when (result) {
        is ChunkedInput.ChunkedResult.Failed -> return chunkDidNotLand(
            text, whichField, masked, before, result.held, result.chunk, result.of, result.retries,
            ChunkedInput.focusNow(fieldPackage, focusedWindowPackage()),
        )
        is ChunkedInput.ChunkedResult.OutOfTime -> return errorJson(
            Response.Status.INTERNAL_ERROR,
            "text_budget_spent",
            "input-text: the host's budget of ${req.budgetMs}ms for ${text.length} " +
                "character(s) had too little left to type and read back chunk " +
                "${result.chunk + 1} of ${result.of} (${TEXT_LAND_MS}ms); " +
                "$whichField went from ${before.length} to ${result.held.length} " +
                "character(s). Nothing more was typed, so the field holds what landed.",
        )
        is ChunkedInput.ChunkedResult.FieldLeft -> return if (result.allSent) {
            newFixedLengthResponse(
                Response.Status.OK,
                "application/json",
                ChunkedInput.leftWithEverythingBody(text, before, result.held, masked, result.of),
            )
        } else {
            errorJson(Response.Status.INTERNAL_ERROR, "field_left", ChunkedInput.stoppedMessage(result, text, whichField, masked))
        }
        is ChunkedInput.ChunkedResult.FocusLeft -> return errorJson(
            Response.Status.INTERNAL_ERROR,
            "focus_left",
            ChunkedInput.stoppedMessage(result, text, whichField, masked) +
                ChunkedInput.focusNow(fieldPackage, focusedWindowPackage()),
        )
        is ChunkedInput.ChunkedResult.Done -> result
    }
    val after = done.held
    val landed = landedAndStayed(lastRead, RunnerWire.textLanded(before, after, text, masked))
    return inputTextAnswer(RunnerWire.inputTextBody(landed, text, before, after, masked, done.chunks, done.retyped), lastRead)
}

/// Whether the text landed, and the read that found it so stayed; with
/// no text no chunk is sent and nothing is read.
private fun landedAndStayed(read: Poll.Held<ChunkedInput.Reading>?, landed: Boolean): Boolean =
    landed && StaysRule.verdictIfRead(read) { "${it.text.length} character(s)" }.ok

private fun inputTextAnswer(body: String, read: Poll.Held<ChunkedInput.Reading>?): Response {
    val marked = StaysRule.mark(JSONObject(body), StaysRule.INPUT_TEXT_STAYS_MS, read)
    return newFixedLengthResponse(Response.Status.OK, "application/json", marked.toString())
}

/// Read the field until the chunk has landed whole, or the budget
/// runs out, and return what it held last.
internal fun SmixHttpServer.awaitChunk(
    node: AccessibilityNodeInfo,
    base: String,
    chunk: String,
    masked: Boolean,
    budgetMs: Long,
): Poll.Held<ChunkedInput.Reading> {
    return Poll.untilItStays(
        budgetMs,
        50,
        StaysRule.INPUT_TEXT_STAYS_MS.toLong(),
        {
            // `refresh` answers whether the node is still in the hierarchy.
            // Ignoring that read a field that had left as holding nothing.
            if (!node.refresh()) {
                ChunkedInput.Reading(base, present = false, focused = false)
            } else {
                ChunkedInput.Reading(
                    FieldText.held(node.text, node.isShowingHintText),
                    present = true,
                    focused = node.isFocused,
                )
            }
        },
        {
            !it.present ||
                ChunkedInput.chunkOutcome(base, it.text, chunk, masked) == ChunkedInput.ChunkOutcome.Landed
        },
    )
}

/// The failure for a chunk that did not land: which chunk, how many
/// times its tail was typed again, and what the field held.
private fun SmixHttpServer.chunkDidNotLand(
    text: String,
    whichField: String,
    masked: Boolean,
    before: String,
    now: String,
    index: Int,
    of: Int,
    retries: Int,
    focusNow: String,
): Response = errorJson(
    Response.Status.INTERNAL_ERROR,
    "text_did_not_land",
    if (masked) {
        "input-text: chunk ${index + 1} of $of did not land in the masked field " +
            "$whichField after $retries retype(s) of its missing tail: it went " +
            "from ${before.length} to ${now.length} characters for ${text.length} " +
            "typed. A masked node reports its length and never its characters, " +
            "so the length is the only evidence there is, and it does not add up."
    } else {
        "input-text: typed \"$text\" into $whichField in $of chunk(s); chunk " +
            "${index + 1} did not land after $retries retype(s) of its missing " +
            "tail. The field held \"$before\" and holds \"$now\". " +
            (
                TextEntry.composedByKeyboard(before, now, text)?.let {
                    TextEntry.composedSentence(it, keyboardPackage()).trimStart()
                } ?: (
                    "Characters are missing from the middle, or there are characters " +
                        "this step did not type — neither is repaired by typing more."
                    )
                )
    } + focusNow,
)

/// The package of the input method's window, when one is up.
private fun SmixHttpServer.keyboardPackage(): String? =
    readWindowRows().firstOrNull { it.type == AccessibilityWindowInfo.TYPE_INPUT_METHOD }?.pkg

/// The package of the window holding the input focus, when the
/// runner can read it.
private fun SmixHttpServer.focusedWindowPackage(): String? {
    val window = instrumentation.automation.windows.firstOrNull { it.isFocused } ?: return null
    val root = window.root ?: return null
    return try {
        root.packageName?.toString()
    } finally {
        root.recycle()
    }
}
