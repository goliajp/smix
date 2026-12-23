// Putting the keyboard away with the back key, and what the route says of
// it: whether the key was pressed, and what was read.
//
// `ok` alone is one answer to two different events. A keyboard that had not
// come up yet when the route looked reads as no keyboard, and the key is
// not pressed; a caller who then finds the keyboard up needs to know that,
// and not that back was pressed and the keyboard came back.

package dev.smix.runner

object KeyboardDismissal {
    const val NO_KEYBOARD = "no keyboard was up at the first look, so no key was pressed"
    const val DISMISSED = "dismissed by the back key"
    const val STILL_UP = "the back key was pressed and the keyboard was still up at the last look"
    const val UNREAD = "the back key was pressed and the route's time ran out before the keyboard was looked at again"

    /** What was read of the keyboard being up (`null` when no look finished), and what was done. */
    data class Outcome(val up: Poll.Held<Boolean>?, val saw: String)

    /**
     * Look until the keyboard has been gone as long as the route asks, or
     * until a look begun once [budgetMs] had passed reads it up.
     *
     * The dismissal is animated, so the window outlives the key press by a
     * frame or two; a single look straight afterwards can catch it still
     * there and call a working dismissal a failure.
     */
    fun awaitKeyboardGone(
        budgetMs: Long,
        isUp: () -> Boolean,
        nowMs: () -> Long = { android.os.SystemClock.elapsedRealtime() },
        pause: (Long) -> Unit = { Thread.sleep(it) },
    ): Poll.Held<Boolean> =
        Poll.untilItStays(budgetMs, 50, StaysRule.HIDE_KEYBOARD_STAYS_MS.toLong(), { isUp() }, { !it }, nowMs, pause)

    /**
     * [firstLook] is [awaitKeyboardGone] with no budget: one look, and the
     * looks that must follow it should the route come to ask that the
     * keyboard stays gone. Read up in any of them, it is a keyboard to put
     * away. [pressBack] presses the key and reads what came of it.
     */
    fun putKeyboardAway(firstLook: () -> Poll.Held<Boolean>, pressBack: () -> Poll.Held<Boolean>?): Outcome {
        val before = firstLook()
        if (before.stayed) return Outcome(before, NO_KEYBOARD)
        val after = pressBack()
        val saw = when {
            after == null -> UNREAD
            after.stayed -> DISMISSED
            else -> STILL_UP
        }
        return Outcome(after, saw)
    }
}
