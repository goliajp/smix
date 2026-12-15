package dev.smix.runner

import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

internal fun SmixHttpServer.serveInputText(session: IHTTPSession): Response {
    // OK MEANS: outcome — the characters are in the field, read
    // back from the node afterwards (v6.4). `input text` cannot
    // report a miss, so the node saying so is the only evidence
    // there is.
    val req = when (val d = TypedRequest.decoded(readBodyString(session), RunnerWire::decodeInputText)) {
        is TypedRequest.Decoded.Ok -> d.req
        is TypedRequest.Decoded.BadRequest -> return newFixedLengthResponse(Response.Status.BAD_REQUEST, "application/json", d.body)
    }
    val rawMode = session.headers["input-dispatch-mode"]
    val mode = InputDispatch.parse(rawMode)
        ?: return errorJson(Response.Status.BAD_REQUEST, "bad_request", InputDispatch.unknown(rawMode ?: ""))
    InputDispatch.refusal(mode, req.setText, TextEntry.typable(req.text))?.let {
        return errorJson(Response.Status.BAD_REQUEST, "bad_request", it)
    }
    val started = android.os.SystemClock.elapsedRealtime()
    val focusPx = focusRectPx(req.focusIn)
    val focusBound = req.focusBoundMs ?: RouteLimits.FOCUS_SETTLE_MS
    // `input text` types into whichever field is focused and says
    // nothing about whether one was, so the focused node is found first.
    //
    // Waiting for the focus rather than sampling once: the caller
    // taps to focus immediately before, and an IME that has not
    // finished coming up has no focused editable node yet. That gap
    // is the whole defect — the second fill on a screen always
    // worked because by then the keyboard was already open.
    return AfterFocus.input(
        FocusInTarget.next(awaitEditableFocus(focusBound, focusPx, req.tapped)),
        ::focusNotInTarget,
        { noFocusedField(session, focusBound) },
    ) { typeInto(req, it, started) }
}

/// Type or set the text into the field the focus is in, and read it back.
private fun SmixHttpServer.typeInto(
    req: TypedRequest.InputText,
    waited: FocusInTarget.Next.GoOn<AccessibilityNodeInfo>,
    started: Long,
): Response {
    val text = req.text
    val want = TypedVerdict.want(req.reads, text)
    val focused = waited.node
    val before = FieldText.held(focused.text, focused.isShowingHintText)
    // The node says whether it masks. Nothing here guesses it from
    // the text: `aaaa` is four of the same character and is not a
    // mask, and a guess would quietly stop checking content for
    // anyone whose password repeats one.
    val masked = focused.isPassword
    val read = TypedWire.Read(masked, req.secret, text.length, before, waited.judged)
    // Name the field. "The focused field holds 0" was a claim about
    // a node the reader could not identify, and the node it meant
    // was not always the one they had asked for — a walk over every
    // window returns the first focused editable node, and while an
    // IME is up that need not be the app's.
    val whichField = focused.viewIdResourceName
        ?: focused.className?.toString()
        ?: "an unnamed node"
    val fieldPackage = focused.packageName?.toString()
    val left = { req.budgetMs?.let { it - (android.os.SystemClock.elapsedRealtime() - started) } ?: Long.MAX_VALUE }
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
        val judged = TypedVerdict.judge(before, want, masked, req.readIntervalMs, TypedVerdict.readBound(req.readBoundMs, left()), { readingOf(focused) })
        focused.recycle()
        val lastHeld = judged.readings.lastOrNull { it.present }?.text ?: before
        if (TextEntry.leftAfterSet(took, judged.readings.last().present)) {
            return okJson(TypedWire.leftWithEverythingBody(read, lastHeld, 1, "setText"))
        }
        val answer = TypedWire.setAnswer(read, judged.decision) {
            TextEntry.setDidNotLand(whichField, took, before, lastHeld, masked, req.secret) +
                ChunkedInput.focusNow(fieldPackage, focusedWindowPackage())
        }
        return newFixedLengthResponse(Response.Status.lookup(answer.status), "application/json", answer.body)
    }
    // In chunks, each read back before the next. One `input text` of
    // 120 characters came back short under load (2 of 10 whole at load
    // 11–15) while 64 held every time; a chunk read back on its own can
    // also tell a dropped tail, which typing its missing part repairs,
    // from anything else, which typing more cannot.
    val result = ChunkedInput.typeInChunks(
        text,
        before,
        masked,
        ChunkedInput.INPUT_CHUNK_POINTS,
        ChunkedInput.INPUT_CHUNK_RETYPES,
        // A chunk is not begun unless its read-back fits in what is left: past
        // the budget there is then only the chunk's `input text`, the one look
        // its poll may begin at the end, and the reads after the keys, which
        // are never fewer than two for a verdict on the text, one
        // readIntervalMs apart, with the one look their poll may begin at the
        // end. The host's table allows for those looks.
        { left() < TEXT_LAND_MS },
        ChunkedInput.judgeFor(req.reads),
    ) { erase, sent, base, chunk ->
        // No `waitForIdle` here: `awaitChunk` polls until the chunk has
        // landed, and the idle wait spent 0.5–0.9 s of every chunk
        // (measured, 2026-09-27) before a read that did not need it.
        if (erase > 0) runShellCommand(RunnerWire.deleteKeysCommand(erase))
        runShellCommand(RunnerWire.inputTextCommand(sent))
        if (req.reads == null) {
            awaitChunk(focused, base, chunk, masked, TEXT_LAND_MS)
        } else {
            readUntil(focused, req.readIntervalMs, TEXT_LAND_MS, TypedVerdict::lastTwoEqual).last()
        }
    }
    val done = when (result) {
        is ChunkedInput.ChunkedResult.Failed -> {
            // Not all the text was sent, so this stays a failure; the reads
            // say whether the field settled on other text or kept changing.
            val settled = TypedVerdict.settled(readUntil(focused, req.readIntervalMs, TypedVerdict.readBound(req.readBoundMs, left()), TypedVerdict::lastTwoEqual))
            focused.recycle()
            return failure(
                "text_did_not_land",
                ChunkedInput.chunkMessage(
                    text, whichField, masked, req.secret, before, result.held, result.chunk, result.of, result.retries,
                    { keyboardPackage() },
                ) + ChunkedInput.focusNow(fieldPackage, focusedWindowPackage()),
                read,
                settled,
            )
        }
        is ChunkedInput.ChunkedResult.OutOfTime -> {
            focused.recycle()
            return errorJson(
                Response.Status.INTERNAL_ERROR,
                "text_budget_spent",
                "input-text: the host's budget of ${req.budgetMs}ms for ${text.length} " +
                    "character(s) had too little left to type and read back chunk " +
                    "${result.chunk + 1} of ${result.of} (${TEXT_LAND_MS}ms); " +
                    "$whichField went from ${before.length} to ${result.held.length} " +
                    "character(s). Nothing more was typed, so the field holds what landed.",
            )
        }
        is ChunkedInput.ChunkedResult.FieldLeft -> {
            focused.recycle()
            return if (result.allSent) {
                okJson(TypedWire.leftWithEverythingBody(read, result.held, result.of))
            } else {
                errorJson(Response.Status.INTERNAL_ERROR, "field_left", ChunkedInput.stoppedMessage(result, text, whichField, masked, req.secret))
            }
        }
        is ChunkedInput.ChunkedResult.FocusLeft -> {
            focused.recycle()
            return errorJson(
                Response.Status.INTERNAL_ERROR,
                "focus_left",
                ChunkedInput.stoppedMessage(result, text, whichField, masked, req.secret) +
                    ChunkedInput.focusNow(fieldPackage, focusedWindowPackage()),
            )
        }
        is ChunkedInput.ChunkedResult.Done -> result
    }
    // The whole field, judged once at two reads in a row that agree.
    val judged = TypedVerdict.judge(before, want, masked, req.readIntervalMs, TypedVerdict.readBound(req.readBoundMs, left()), { readingOf(focused) })
    focused.recycle()
    return okJson(TypedWire.inputTextBody(read, judged.decision, done.chunks, done.retyped, "type"))
}

private fun okJson(body: String): Response = newFixedLengthResponse(Response.Status.OK, "application/json", body)

private fun failure(kind: String, message: String, read: TypedWire.Read, d: TypedVerdict.Decision): Response =
    newFixedLengthResponse(Response.Status.INTERNAL_ERROR, "application/json", TypedWire.failureBody(kind, message, read, d))

/// The focus was seen outside what was tapped: nothing was typed.
internal fun focusNotInTarget(r: FocusInTarget.Next.Refuse): Response = okJson(
    TypedWire.focusNotInTargetBody(r.elsewhere.identifier, r.elsewhere.className, r.elsewhere.frame, r.elsewhere.tappedTakesText, r.waitedMs),
)

/// No field took the focus. Who is over the app, in the failure that it caused.
///
/// A consumer lost six seconds and a screenshot to this: their
/// keyboard had opened its own promotion dialog over the field,
/// and every word of this message was about focus. The walk was
/// already being done next door for `keyboardIsUp`.
private fun SmixHttpServer.noFocusedField(session: IHTTPSession, boundMs: Long): Response =
    newFixedLengthResponse(
        Response.Status.INTERNAL_ERROR,
        "application/json",
        AfterFocus.noFocusedFieldBody(boundMs, readWindowRows(), appUnderTest(session)),
    )

/// One read of the field; `refresh` answers whether the node is still
/// in the hierarchy, and ignoring that read a field that had left as
/// holding nothing.
private fun readingOf(node: AccessibilityNodeInfo): ChunkedInput.Reading =
    if (!node.refresh()) {
        ChunkedInput.Reading("", present = false, focused = false)
    } else {
        ChunkedInput.Reading(FieldText.held(node.text, node.isShowingHintText), present = true, focused = node.isFocused)
    }

/// Read the field every [intervalMs] until [done] says yes of the reads so
/// far, or [boundMs] has passed.
internal fun readUntil(
    node: AccessibilityNodeInfo,
    intervalMs: Long,
    boundMs: Long,
    done: (List<ChunkedInput.Reading>) -> Boolean,
): List<ChunkedInput.Reading> = TypedVerdict.gatherReadings(intervalMs, boundMs, { readingOf(node) }, done)

/// Read the field until the chunk has landed whole, or the budget
/// runs out, and return what it held last.
internal fun SmixHttpServer.awaitChunk(
    node: AccessibilityNodeInfo,
    base: String,
    chunk: String,
    masked: Boolean,
    budgetMs: Long,
): ChunkedInput.Reading {
    return Poll.until(
        budgetMs,
        50,
        { readingOf(node).let { if (it.present) it else it.copy(text = base) } },
        {
            !it.present ||
                ChunkedInput.chunkOutcome(base, it.text, chunk, masked) == ChunkedInput.ChunkOutcome.Landed
        },
    )
}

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
