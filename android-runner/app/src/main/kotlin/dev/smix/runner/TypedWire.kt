// The answers of /input-text and /clear-text about what the field read.
//
// What was typed is in no key: counts end in `Length`. What a field that
// does not mask reads is sent as `heldText` / `previousText` /
// `remainsText` only where the host prints it (a field that differs, one
// still changing, one not emptied), and never when the caller declared the
// text a secret. `saw` is built from lengths and words alone.

package dev.smix.runner

import org.json.JSONArray
import org.json.JSONObject

object TypedWire {
    /** One reading after the keys, with what the route knows of the field. */
    data class Read(
        val masked: Boolean,
        val secret: Boolean,
        val typedLength: Int,
        val before: String,
        val judged: String?,
        /** the field typed into, as it was before the keys */
        val focused: FocusInTarget.Node? = null,
    ) {
        val showsText: Boolean get() = !masked && !secret
    }

    private fun base(r: Read): JSONObject = JSONObject()
        .put("masked", r.masked)
        .put("identifiedBy", "node")
        .put("typedLength", r.typedLength)
        .put("beforeLength", r.before.length)
        .putOpt("focusJudged", r.judged)

    /** The keys of a verdict on the field: `readOutcome` and what it rests on. */
    fun verdictKeys(r: Read, d: TypedVerdict.Decision): JSONObject {
        val obj = base(r)
        when (d) {
            is TypedVerdict.Decision.Matched -> obj.put("readOutcome", "matched").put("heldLength", d.held.length)
            is TypedVerdict.Decision.Differs -> {
                obj.put("readOutcome", "differs").put("heldLength", d.held.length)
                if (r.showsText) obj.put("heldText", d.held)
                obj.put("saw", "the field went from ${r.before.length} to ${d.held.length} character(s) for ${r.typedLength} typed, at two reads in a row")
            }
            is TypedVerdict.Decision.Unread -> {
                obj.put("readOutcome", "unread").put("unreadBecause", d.because)
                d.held?.let { obj.put("heldLength", it.length) }
                d.previous?.let { obj.put("previousLength", it.length) }
                if (r.showsText && d.because == "still_changing") {
                    obj.putOpt("heldText", d.held).putOpt("previousText", d.previous)
                }
                obj.put("saw", unreadSaw(d))
            }
            TypedVerdict.Decision.LookAgain -> error("a verdict is written, not a look still to make")
        }
        return obj
    }

    private fun unreadSaw(d: TypedVerdict.Decision.Unread): String = when (d.because) {
        "field_left" -> "the field left the screen before it could be read twice"
        "focus_moved" -> "the field lost the focus holding ${d.held?.length} character(s)"
        else -> "the field still changed when the bound passed: it read ${d.previous?.length} and then ${d.held?.length} character(s)"
    }

    /** Said only beside `focusJudged`: without it nothing tells whose field this is. */
    private fun typedInto(r: Read): JSONObject? =
        r.focused?.takeIf { r.judged != null }?.let { nodeObject(it.identifier.orEmpty(), it.type, FocusInTarget.frameOf(it)) }

    private fun nodeObject(identifier: String, className: String, frame: List<Int>): JSONObject =
        JSONObject().put("identifier", identifier).put("type", className).put("frame", JSONArray(frame))

    /** The 200 answer of the read after the keys. */
    fun inputTextBody(r: Read, d: TypedVerdict.Decision, chunks: Int, retyped: Int, method: String): String {
        val ok = d !is TypedVerdict.Decision.Differs
        val obj = verdictKeys(r, d).putOpt("focused", if (ok) typedInto(r) else null)
        obj.put("ok", ok).put("status", if (ok) "ok" else "text_did_not_land")
            .put("method", method).put("chunks", chunks).put("retyped", retyped)
        if (!ok) obj.put("error", "text_did_not_land")
        return obj.toString()
    }

    /** An HTTP status and the body sent with it. */
    data class Answer(val status: Int, val body: String)

    /**
     * The answer of a set, decided by the reads alone: whether the node took
     * `ACTION_SET_TEXT` is no verdict, since a node can refuse the action and
     * still end up holding the text, or take it and hold other text.
     * [message] is asked only for a field that differs.
     */
    fun setAnswer(r: Read, d: TypedVerdict.Decision, message: () -> String): Answer = when (d) {
        is TypedVerdict.Decision.Differs -> Answer(500, failureBody("text_did_not_land", message(), r, d))
        is TypedVerdict.Decision.Matched, is TypedVerdict.Decision.Unread -> Answer(200, inputTextBody(r, d, 1, 0, "setText"))
        TypedVerdict.Decision.LookAgain -> error("a verdict is written, not a look still to make")
    }

    /** A 500 that keeps its `error` and `message` and says what the field read. */
    fun failureBody(kind: String, message: String, r: Read, d: TypedVerdict.Decision): String =
        SessionWire.errorBody(kind, message, verdictKeys(r, d))

    /**
     * The 500 of typing that stopped when its field left or lost the focus
     * with text still to send. The error is also the reason no reading
     * stands, and `chunksSent` counts what had gone out. [over] is what
     * [ChunkedInput.focusNow] says.
     */
    fun stopped(result: ChunkedInput.ChunkedResult, text: String, whichField: String, r: Read, over: String): Answer {
        val (kind, chunk) = when (result) {
            is ChunkedInput.ChunkedResult.FieldLeft -> "field_left" to result.chunk
            is ChunkedInput.ChunkedResult.FocusLeft -> "focus_left" to result.chunk
            else -> error("stopped is for a field that left or lost focus, not $result")
        }
        fun said(secret: Boolean) = ChunkedInput.stoppedMessage(result, text, whichField, r.masked, secret) + over
        val keys = base(r).put("readOutcome", "unread").put("unreadBecause", kind)
            .put("saw", said(secret = true)).put("chunksSent", chunk + 1)
        return Answer(500, SessionWire.errorBody(kind, said(r.secret), keys))
    }

    /**
     * The answer for a field that left the screen once everything had been
     * sent: the app took it and moved on, so there is nothing to read it
     * back from. Said as that, `readBack: unread`, rather than as a field
     * that holds nothing.
     */
    fun leftWithEverythingBody(r: Read, lastHeld: String, chunks: Int, method: String? = null): String = base(r)
        .putOpt("focused", typedInto(r))
        .put("ok", true)
        .putOpt("method", method)
        .put("status", "field_left")
        .put("readBack", "unread")
        .put("readOutcome", "unread")
        .put("unreadBecause", "field_left")
        .put("saw", "the field left the screen after everything was sent, holding ${lastHeld.length} character(s) when last read")
        .put("chunks", chunks)
        .put("lastReadLength", lastHeld.length)
        .toString()

    /**
     * Where the focus is, when it is not in what was tapped: never any text
     * the node holds. `tappedSeen` is written only as false, and
     * `sharedName` only as true, for a name that more than one goes by.
     */
    fun focusNotInTargetBody(e: FocusInTarget.FocusElsewhere, waitedMs: Long): String {
        val not = if (e.tappedSeen) "not in what was tapped" else "and no element on the screen carries what was tapped"
        return JSONObject()
            .put("ok", false)
            .put("error", "focus_not_in_target")
            .put("focused", nodeObject(e.identifier, e.className, e.frame))
            .put("tappedTakesText", e.tappedTakesText)
            .putOpt("tappedSeen", if (e.tappedSeen) null else false)
            .putOpt("sharedName", if (e.shared == null) null else true)
            .put("waitedMs", waitedMs)
            .put(
                "saw",
                "the focus is in ${e.className}" + (if (e.identifier.isEmpty()) "" else " ${e.identifier}") +
                    " at ${e.frame}, $not, after ${waitedMs}ms" + (e.shared?.let(::sharedSaw) ?: ""),
            )
            .toString()
    }

    private fun sharedSaw(s: FocusInTarget.Shared): String =
        "; ${s.count} ${s.of.word} carry the name that was tapped, " + if (s.hasPlace) {
            "so the place of the tap decides and the focused field does not hold it"
        } else {
            "and the request sent no place, so nothing tells them apart"
        }
}
