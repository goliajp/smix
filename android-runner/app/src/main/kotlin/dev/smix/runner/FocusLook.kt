// One look for the focus, over what the route reads of the screen, and the
// line it writes in the device log.

package dev.smix.runner

object FocusLook {
    /** What a look may read: the focused node itself, it and its ancestors, the walk of every window, and the box. */
    class Reads<T>(
        val node: (T) -> FocusInTarget.Node,
        val chain: (T, FocusInTarget.Tapped) -> List<FocusInTarget.Node>,
        val carriers: (FocusInTarget.Tapped) -> FocusInTarget.Carriers,
        val box: (T) -> FocusInTarget.Box,
    )

    /**
     * One look at [focused], null when no field holds the focus. [accepted]
     * is the field an earlier look of the same request went on with: found
     * again, it stands with its word and nothing is counted or walked,
     * wherever its own clear has moved it. Any other node is judged as in
     * the first look.
     */
    fun <T : Any> look(
        focused: T?,
        tapped: FocusInTarget.Tapped?,
        place: FocusInTarget.Place?,
        accepted: FocusInTarget.Next.GoOn<T>?,
        reads: Reads<T>,
    ): FocusInTarget.Look<T> {
        if (focused == null) return FocusInTarget.Look(null, null, null)
        if (accepted != null && focused == accepted.node) return FocusInTarget.Look(focused, accepted.judged, null)
        val seen = tapped?.let { FocusInTarget.decide(reads.chain(focused, it), { reads.carriers(it) }, it) }
        return FocusInTarget.lookAt(focused, reads.node(focused), seen, place) { reads.box(focused) }
    }

    /** The word of [look]; `-` for a field kept without being judged, the request having named nothing. */
    fun word(look: FocusInTarget.Look<*>): String {
        val elsewhere = look.elsewhere
        return when {
            look.node != null -> look.judged ?: "-"
            elsewhere == null -> "noFocusSeen"
            elsewhere.tappedSeen -> "elsewhere"
            else -> "tappedNotSeen"
        }
    }

    /**
     * [walkMs] is the time of the walk that counted, [walked] what it gave;
     * both null for a look that made none.
     */
    fun line(ms: Long, walkMs: Long?, walked: FocusInTarget.Carriers?, look: FocusInTarget.Look<*>): String {
        val count = when (walked?.whole) {
            null -> "-"
            true -> "full"
            false -> "partial"
        }
        return "smix-runner: fill-focus-look ms=$ms walkMs=${walkMs ?: "-"} seen=${word(look)} count=$count"
    }
}
