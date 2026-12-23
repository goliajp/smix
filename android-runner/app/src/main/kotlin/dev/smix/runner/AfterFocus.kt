// What /input-text and /clear-text do once the wait for the focus has ended.
//
// A focus seen outside what was tapped, and no focus at all, are answered
// before anything is cleared or typed: a set, a delete key or an `input
// text` goes to the field the focus is in, which is not the one asked for.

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
     * /clear-text: the same, and [spent] for a null [next], a focus not
     * looked for because the route's limit was over. Only a field the focus
     * is in is cleared.
     */
    fun <N, R> clear(
        next: FocusInTarget.Next<N>?,
        refuse: (FocusInTarget.Next.Refuse) -> R,
        noField: () -> R,
        spent: () -> R,
        clear: (FocusInTarget.Next.GoOn<N>) -> R,
    ): R = when (next) {
        is FocusInTarget.Next.Refuse -> refuse(next)
        FocusInTarget.Next.NoFocusedField -> noField()
        null -> spent()
        is FocusInTarget.Next.GoOn -> clear(next)
    }

    /**
     * A focus outside what was tapped, on either route. A 200: the host
     * reads `focused` from an answer, and a 500 with no `readOutcome` is an
     * error whose body it does not read.
     */
    fun refusal(r: FocusInTarget.Next.Refuse): TypedWire.Answer =
        TypedWire.Answer(200, TypedWire.focusNotInTargetBody(r.elsewhere, r.waitedMs))

    /** /clear-text with no focused field after [boundMs]: nothing was sent, and what is over [app]. */
    fun nothingToClear(boundMs: Long, rows: List<WindowRules.Row>, app: String?): TypedWire.Answer =
        TypedWire.Answer(
            200,
            SessionWire.noFieldToClearBody(
                "no field that takes text had the focus after ${boundMs}ms." + above(rows, app),
            ),
        )

    /** The 500 of /input-text for no focused field after [boundMs], naming what is over [app]. */
    fun noFocusedFieldBody(boundMs: Long, rows: List<WindowRules.Row>, app: String?): String =
        RunnerWire.noFocusedFieldEnvelope(ChunkedInput.noFocusedFieldMessage(boundMs) + above(rows, app), rows)

    private fun above(rows: List<WindowRules.Row>, app: String?): String =
        WindowRules.windowStackSentence(rows, app).let { if (it.isEmpty()) "" else " $it" }
}
