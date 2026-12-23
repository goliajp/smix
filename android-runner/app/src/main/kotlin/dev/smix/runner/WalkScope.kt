// Which windows a look walks for the nodes that carry what was tapped.
//
// The windows that can hold the answer come first: every application window
// (a dialog, a popup, another app on screen), the window of the focused node,
// and any other window, the keyboard's too, whose touchable area holds the
// place of the tap. The rest are walked only when that scope leaves the
// answer open: no node in it carries the name, or the host said its tree
// gives the name to more than one element and the scope counted fewer than
// two fields. With no place sent every window is walked.

package dev.smix.runner

object WalkScope {
    /** A window as the walk sees it: its id, whether it is an application's, and where it takes touches. */
    data class Window(val id: Int, val application: Boolean, val touch: List<HitChain.Box>)

    /** The windows walked first, each once, in the order they are given. */
    fun windowsToWalk(windows: List<Window>, focusedWindow: Int, place: FocusInTarget.Place?): List<Window> {
        if (place == null) return windows
        return windows.filter { w ->
            w.application || w.id == focusedWindow || w.touch.any { it.contains(place.x, place.y) }
        }
    }

    /** The windows left once [walked] has been walked. */
    fun rest(windows: List<Window>, walked: List<Window>): List<Window> {
        val ids = walked.map { it.id }.toSet()
        return windows.filter { it.id !in ids }
    }

    /**
     * Whether what the scoped walk gave leaves the answer open, so every
     * window left is walked: an identifier was sent and no node in scope
     * carries it, whatever carries the label; none was sent and no node
     * carries the label or words; or the host said the name is shared and
     * fewer than two fields were counted.
     */
    fun widens(scoped: FocusInTarget.Carriers, t: FocusInTarget.Tapped): Boolean = with(FocusInTarget) {
        val unseen = if (t.identifier != null) scoped.byIdentifier.isEmpty() else scoped.byLabelOrWords.isEmpty()
        unseen || (t.shared && scoped.fields(t) < 2)
    }
}
