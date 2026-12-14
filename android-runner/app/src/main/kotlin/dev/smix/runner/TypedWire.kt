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

    /** The 200 answer of the read after the keys. */
    fun inputTextBody(r: Read, d: TypedVerdict.Decision, chunks: Int, retyped: Int, method: String): String {
        val obj = verdictKeys(r, d)
        val ok = d !is TypedVerdict.Decision.Differs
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
     * The answer for a field that left the screen once everything had been
     * sent: the app took it and moved on, so there is nothing to read it
     * back from. Said as that, `readBack: unread`, rather than as a field
     * that holds nothing.
     */
    fun leftWithEverythingBody(r: Read, lastHeld: String, chunks: Int, method: String? = null): String = base(r)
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

    /** Where the focus is, when it is not in what was tapped: never any text the node holds. */
    fun focusNotInTargetBody(identifier: String, type: String, frame: List<Int>, tappedTakesText: Boolean, waitedMs: Long): String =
        JSONObject()
            .put("ok", false)
            .put("error", "focus_not_in_target")
            .put("focused", JSONObject().put("identifier", identifier).put("type", type).put("frame", JSONArray(frame)))
            .put("tappedTakesText", tappedTakesText)
            .put("waitedMs", waitedMs)
            .put(
                "saw",
                "the focus is in $type" + (if (identifier.isEmpty()) "" else " $identifier") +
                    " at $frame, not in what was tapped, after ${waitedMs}ms",
            )
            .toString()
}
