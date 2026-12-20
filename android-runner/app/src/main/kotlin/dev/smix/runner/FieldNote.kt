// The field a fill's tap reached, noted the moment before the touch.
//
// A field the keyboard pans away from the place of the tap no longer holds
// that place when the runner looks for the focus. What tells it is the same
// field is identity, not place: the node under the point at the tap, the one
// the host resolved, is the node that has the focus now. Identity is the
// node's window and source id, and the node must still read as it did:
// the same identifier, label, class, hint and text, and for a node of a real
// view the same row and column of the list it is in. A view a list rebinds
// to another row changes its position and is not taken. A Compose node gets
// a new id when its slot is reused, so identity with the names and the text
// is enough there.

package dev.smix.runner

object FieldNote {
    /** A node under the point, with only those of its children whose bounds hold the point too. */
    class Under<T>(val ref: T, val bounds: HitChain.Box, val takesText: Boolean, val children: List<Under<T>>)

    /** A window: its layer, where it takes touches, and what stands for it. */
    class Window<W>(val layer: Int, val touch: List<HitChain.Box>, val ref: W)

    /** The window on top whose touchable area holds `(x, y)`, or null: only its nodes can take the touch. */
    fun <W> topmost(windows: List<Window<W>>, x: Int, y: Int): Window<W>? =
        windows.filter { w -> w.touch.any { it.contains(x, y) } }.maxByOrNull { it.layer }

    /**
     * The innermost node that takes text, under [root]; null when there is
     * none, or when two have neither below the other.
     */
    fun <T> innermost(root: Under<T>): Under<T>? = inner(root).singleOrNull()

    private fun <T> inner(n: Under<T>): List<Under<T>> {
        val below = n.children.flatMap { inner(it) }
        return if (below.isEmpty() && n.takesText) listOf(n) else below
    }

    /**
     * Whether [bounds] is what the host resolved: inside its [box]
     * `[left, top, right, bottom]` within [slack] pixels, or, for a box of no
     * size, holding the point.
     */
    fun inHostBox(bounds: HitChain.Box, box: IntArray, slack: Int, x: Int, y: Int): Boolean {
        if (box[2] <= box[0] && box[3] <= box[1]) {
            return RunnerWire.nodeHoldsPoint(bounds.left, bounds.top, bounds.right, bounds.bottom, x, y)
        }
        return bounds.left >= box[0] - slack && bounds.top >= box[1] - slack &&
            bounds.right <= box[2] + slack && bounds.bottom <= box[3] + slack
    }

    /** Where a node stands in the list it is in. */
    sealed class Position {
        /** A Compose node: its slot is told by its own id. */
        object Compose : Position()

        /**
         * A node of a real view. [item] is the row and column of its nearest
         * ancestor-or-self that has one; [orphan] is true when an ancestor
         * says it is a collection and nothing between gives an item.
         */
        data class View(val item: Pair<Int, Int>?, val orphan: Boolean) : Position()
    }

    /** What the note keeps of the node, and what a look reads of it again. */
    data class Seen(
        val identifier: String?,
        val label: String?,
        val className: String?,
        val hint: String?,
        val text: String?,
        val position: Position,
    )

    /** Whether the node read [now] is still the one [noted], by every guard but its identity. */
    fun same(noted: Seen, now: Seen): Boolean =
        noted.identifier == now.identifier &&
            noted.label == now.label &&
            noted.className == now.className &&
            noted.hint == now.hint &&
            noted.text == now.text &&
            samePlaceInList(noted.position, now.position)

    private fun samePlaceInList(a: Position, b: Position): Boolean = when {
        a is Position.Compose && b is Position.Compose -> true
        a is Position.View && b is Position.View -> {
            val negative = listOfNotNull(a.item, b.item).any { it.first < 0 || it.second < 0 }
            !a.orphan && !b.orphan && !negative && a.item == b.item
        }
        else -> false
    }

    /** The key a Compose node lists among its extra data, and nothing else does. */
    const val COMPOSE_EXTRA = "androidx.compose.ui.semantics.id"

    /** The request's top-level `fieldNote`, or null when absent; not a whole number is a bad request. */
    fun numberOf(req: org.json.JSONObject): Long? = when (val raw = req.opt("fieldNote")) {
        null, org.json.JSONObject.NULL -> null
        is Int -> raw.toLong()
        is Long -> raw
        else -> throw IllegalArgumentException("fieldNote must be a whole number, not $raw")
    }

    /** The tap's `noteField`, `[nx, ny, nw, nh]`, or null when absent. */
    fun askedOf(payload: String): RunnerWire.NormRect? {
        val o = org.json.JSONObject(payload)
        if (!o.has("noteField") || o.isNull("noteField")) return null
        val a = o.optJSONArray("noteField")
        val n = (0 until 4).map { a?.opt(it) as? Number }
        if (a == null || a.length() != 4 || n.any { it == null }) {
            throw IllegalArgumentException("noteField must be four numbers")
        }
        return RunnerWire.NormRect(n[0]!!.toDouble(), n[1]!!.toDouble(), n[2]!!.toDouble(), n[3]!!.toDouble())
    }
}
