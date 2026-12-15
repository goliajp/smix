// What /input-text and /clear-text do once the wait for the focus has ended.
//
// A focus seen outside what was tapped is answered before anything is
// cleared or typed: a set, a delete key or an `input text` goes to the field
// the focus is in, which is not the one asked for.

package dev.smix.runner

object AfterFocus {
    /** /input-text: a refusal and no focused field are answered as they are; only a field the focus is in is typed into. */
    fun <N, R> input(
        next: FocusInTarget.Next<N>,
        refuse: (FocusInTarget.Next.Refuse) -> R,
        noField: () -> R,
        type: (FocusInTarget.Next.GoOn<N>) -> R,
    ): R = when (next) {
        is FocusInTarget.Next.Refuse -> refuse(next)
        FocusInTarget.Next.NoFocusedField -> noField()
        is FocusInTarget.Next.GoOn -> type(next)
    }

    /**
     * /clear-text: a refusal is answered as it is. With no focused field, or
     * none looked for because the route's limit was spent, [clear] gets
     * null and the clear goes by delete keys.
     */
    fun <N, R> clear(
        next: FocusInTarget.Next<N>?,
        refuse: (FocusInTarget.Next.Refuse) -> R,
        clear: (FocusInTarget.Next.GoOn<N>?) -> R,
    ): R = when (next) {
        is FocusInTarget.Next.Refuse -> refuse(next)
        FocusInTarget.Next.NoFocusedField, null -> clear(null)
        is FocusInTarget.Next.GoOn -> clear(next)
    }

    /** The 500 of /input-text for no focused field after [boundMs], naming what is over [app]. */
    fun noFocusedFieldBody(boundMs: Long, rows: List<WindowRules.Row>, app: String?): String {
        val above = WindowRules.windowStackSentence(rows, app)
        return RunnerWire.noFocusedFieldEnvelope(
            ChunkedInput.noFocusedFieldMessage(boundMs) + if (above.isEmpty()) "" else " $above",
            rows,
        )
    }
}
