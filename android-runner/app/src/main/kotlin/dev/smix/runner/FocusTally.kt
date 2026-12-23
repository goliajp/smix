// How many fields go by the name that was tapped.
//
// A field goes by a name when it carries it or lies under an element that
// does, and no other node that takes text lies below it: a search field
// around its one input is one field, an editable parent over two is two.
// The identifier and the label or words are counted apart, since which of
// them the name goes by is known only once the walk is over.

package dev.smix.runner

class FocusTally(private val tapped: FocusInTarget.Tapped) {
    private class Open(val takesText: Boolean, val byIdentifier: Boolean, val byLabelOrWords: Boolean) {
        var fieldBelow = false
    }

    private val open = ArrayDeque<Open>()
    private val byIdentifier = mutableListOf<FocusInTarget.Node>()
    private val byLabelOrWords = mutableListOf<FocusInTarget.Node>()
    private var identifierFields = 0
    private var labelOrWordsFields = 0
    private var whole = true

    /** The walk reached [n]; [leave] follows once every child has been walked. */
    fun enter(n: FocusInTarget.Node) {
        val identifier = FocusInTarget.byIdentifier(n, tapped)
        val words = FocusInTarget.byLabelOrWords(n, tapped)
        if (identifier) byIdentifier += n
        if (words) byLabelOrWords += n
        val above = open.lastOrNull()
        open.addLast(Open(n.takesText, identifier || above?.byIdentifier == true, words || above?.byLabelOrWords == true))
    }

    fun leave() {
        val n = open.removeLast()
        if (n.takesText && !n.fieldBelow) {
            if (n.byIdentifier) identifierFields++
            if (n.byLabelOrWords) labelOrWordsFields++
        }
        if (n.takesText || n.fieldBelow) open.lastOrNull()?.fieldBelow = true
    }

    /** A window or a child could not be fetched: what it holds is in no count. */
    fun missed() {
        whole = false
    }

    fun carriers(): FocusInTarget.Carriers =
        FocusInTarget.Carriers(byIdentifier, byLabelOrWords, identifierFields, labelOrWordsFields, whole)
}
