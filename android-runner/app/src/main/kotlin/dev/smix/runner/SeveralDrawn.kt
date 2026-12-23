package dev.smix.runner

/// The elements a View draws itself under a point, where there is more than
/// one: a chart's paths overlap as rectangles and not as shapes, and the
/// chart alone knows which of them a touch is on.
///
/// It is so whoever takes the touch: a chart that lets touches through has a
/// parent or a listener that asks the chart the same question.
class SeveralDrawn(private val px: Int, private val py: Int) {
    data class Element(val id: String, val label: String, val text: String, val bounds: HitChain.Box)

    /// One list a View, topmost element first.
    val groups = mutableListOf<List<Element>>()

    /// `reached` is the children of `host` the touch went through, topmost
    /// first. What lies under a child that took it is not among them.
    fun look(host: HitChain.Node, reached: List<HitChain.Node>) {
        if (host.virtual) return
        val drawn = reached.filter { it.virtual }.flatMap { named(it, host) }
        if (drawn.size > 1) groups.add(drawn)
    }

    /// `n`, or the named elements inside it in its place. One with no id that
    /// is exactly as large as the host stands for the whole of it, and is no
    /// second candidate. A provider may place a part outside the group it
    /// lists it in, so a group that misses the point is still looked into.
    private fun named(n: HitChain.Node, host: HitChain.Node): List<Element> {
        val inside = n.children.asReversed().flatMap { named(it, host) }
        val says = n.label.isNotEmpty() || n.text.isNotEmpty()
        val candidate = n.bounds.contains(px, py) && (n.id.isNotEmpty() || (says && n.bounds != host.bounds))
        return inside.ifEmpty { if (candidate) listOf(Element(n.id, n.label, n.text, n.bounds)) else emptyList() }
    }
}
