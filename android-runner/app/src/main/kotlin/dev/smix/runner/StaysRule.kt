// How long the state a route asked for must be read at every look before
// the route answers that it is so, and what an answer read once says.
//
// One look that reads the state asked for is a reading of that instant. A
// route with a span reads the state until it has stayed that long; one
// without answers at its first look, and says so in a successful answer as
// `readOnce: true`. No route has a span. The keyboard was read up at the
// first read after `/hide-keyboard` had answered, when it was hidden within
// a second of being raised; the cause is not known.

package dev.smix.runner

import org.json.JSONObject

object StaysRule {
    const val FOREGROUND_STAYS_MS = 0
    const val HIDE_KEYBOARD_STAYS_MS = 0
    const val CLEAR_TEXT_STAYS_MS = 0
    const val INPUT_TEXT_STAYS_MS = 0
    const val WINDOW_SIZE_STAYS_MS = 0

    /** Every route that answers through this rule, with how long it reads. */
    val ROUTES: Map<String, Int> = linkedMapOf(
        "/foreground" to FOREGROUND_STAYS_MS,
        "/hide-keyboard" to HIDE_KEYBOARD_STAYS_MS,
        "/clear-text" to CLEAR_TEXT_STAYS_MS,
        "/input-text" to INPUT_TEXT_STAYS_MS,
        "/window-size" to WINDOW_SIZE_STAYS_MS,
    )

    /** Whether the state stayed as asked, and what was read last. */
    data class Verdict(val ok: Boolean, val saw: String)

    /**
     * The verdict on what [Poll.untilItStays] read; `null` where no look
     * finished. A state read as asked and then lost says so beside the
     * last read, with how often it was lost.
     */
    fun <T> verdict(held: Poll.Held<T>?, describe: (T) -> String): Verdict {
        if (held == null) return Verdict(false, "no look finished")
        val last = describe(held.last)
        return when {
            held.stayed -> Verdict(true, last)
            held.left == 0 -> Verdict(false, last)
            else -> Verdict(false, "$last (read as asked and lost ${held.left} time(s))")
        }
    }

    /**
     * [verdict] where a look was made. A route that needed no look, as
     * `/input-text` with no text sends no chunk and reads nothing, has
     * no state that could have been lost.
     */
    fun <T> verdictIfRead(held: Poll.Held<T>?, describe: (T) -> String): Verdict =
        if (held == null) Verdict(true, "nothing was read") else verdict(held, describe)

    /**
     * [body], marked `readOnce` when it is a success that rests on a state
     * read at one look: [held] is what the route read, `null` where it
     * made no look.
     */
    fun mark(body: JSONObject, staysMs: Int, held: Poll.Held<*>?): JSONObject =
        if (staysMs == 0 && held != null && body.optBoolean("ok")) body.put("readOnce", true) else body
}
