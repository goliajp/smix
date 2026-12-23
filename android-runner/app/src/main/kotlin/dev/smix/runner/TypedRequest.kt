// The requests of /input-text and /clear-text.
//
// Every key past `text` is optional: a host older than this runner sends
// none of them and is answered as before, except that a `tapped` with no
// `focusBoundMs` is refused, since the bound is what the host waits by.

package dev.smix.runner

import org.json.JSONObject

object TypedRequest {
    /// What to type, and — when the caller named a field — where they
    /// tapped to focus it.
    ///
    /// `focusRect` absent means "wherever focus is". That is what a bare
    /// `inputText` step means, and what a client older than this field
    /// sends, so it is a decision rather than an omission; see
    /// `focusAccepts`.
    /// `budgetMs` is how long the host will wait for the answer, less the
    /// time it keeps for the answer to arrive; null from a caller that
    /// named none, which leaves the typing unbounded as before.
    /// `setText` puts the text in with `ACTION_SET_TEXT` whatever it is;
    /// otherwise text `input text` can type is typed.
    data class InputText(
        val text: String,
        val focusIn: RunnerWire.NormRect?,
        val budgetMs: Long?,
        val setText: Boolean = false,
        val reads: String? = null,
        val secret: Boolean = false,
        val readIntervalMs: Long = TypedVerdict.READ_INTERVAL_MS,
        val readBoundMs: Long = TypedVerdict.READ_BOUND_MS,
        val tapped: FocusInTarget.Tapped? = null,
        val focusBoundMs: Long? = null,
        /** The number the fill's tap answered for what it noted under its point. */
        val fieldNote: Long? = null,
    )

    data class ClearText(
        val focusIn: RunnerWire.NormRect?,
        val tapped: FocusInTarget.Tapped?,
        val focusBoundMs: Long?,
        val secret: Boolean,
        val clearBoundMs: Long,
        val fieldNote: Long? = null,
        /** Clear by a set from the start: no select all, no Delete. */
        val setFirst: Boolean = false,
    )

    fun decodeInputText(payload: String): InputText {
        val req = JSONObject(payload)
        val budgetMs = if (req.has("budgetMs")) req.getLong("budgetMs") else null
        val setText = when (val method = req.optString("method", "type")) {
            "type" -> false
            "setText" -> true
            else -> throw IllegalArgumentException("method must be type or setText, not $method")
        }
        val tapped = FocusInTarget.tappedOf(req)
        return InputText(
            req.getString("text"),
            focusRect(req),
            budgetMs,
            setText,
            reads = if (req.has("reads")) req.getString("reads") else null,
            secret = req.optBoolean("secret", false),
            readIntervalMs = TypedVerdict.readInterval(req.opt("readIntervalMs")),
            readBoundMs = req.optLong("readBoundMs", TypedVerdict.READ_BOUND_MS),
            tapped = tapped,
            focusBoundMs = FocusInTarget.focusBound(req.opt("focusBoundMs"), tapped != null, RouteLimits.FOCUS_SETTLE_MS),
            fieldNote = FieldNote.numberOf(req),
        )
    }

    /// The clear that precedes a fill needs the same target, or it
    /// empties the field that happened to have focus — measured on
    /// emulator-5554, a fill naming one field erased another.
    fun decodeClearText(payload: String): ClearText {
        val req = if (payload.isBlank()) JSONObject() else JSONObject(payload)
        val tapped = FocusInTarget.tappedOf(req)
        return ClearText(
            focusRect(req),
            tapped,
            FocusInTarget.focusBound(req.opt("focusBoundMs"), tapped != null, RouteLimits.FOCUS_SETTLE_MS),
            req.optBoolean("secret", false),
            minOf(req.optLong("clearBoundMs", RouteLimits.CLEAR_BOUND_MAX_MS), RouteLimits.CLEAR_BOUND_MAX_MS),
            FieldNote.numberOf(req),
            req.optBoolean("setFirst", false),
        )
    }

    private fun focusRect(req: JSONObject): RunnerWire.NormRect? =
        if (req.has("focusRect")) {
            val a = req.getJSONArray("focusRect")
            RunnerWire.NormRect(a.getDouble(0), a.getDouble(1), a.getDouble(2), a.getDouble(3))
        } else {
            null
        }

    sealed class Decoded<out T> {
        data class Ok<T>(val req: T) : Decoded<T>()

        /** HTTP 400 with `{"error":"bad_request","message":…}`, the body every bad request of this runner has. */
        data class BadRequest(val status: Int, val body: String) : Decoded<Nothing>()
    }

    /** A refusal of the decoder is a bad request, not the server's 500 `internal_error`. */
    fun <T> decoded(payload: String, decode: (String) -> T): Decoded<T> = try {
        Decoded.Ok(decode(payload))
    } catch (e: IllegalArgumentException) {
        Decoded.BadRequest(400, SessionWire.errorBody("bad_request", e.message ?: "bad request"))
    }
}
