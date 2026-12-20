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

    /** Why a fill's tap noted no field, as the log line spells it. */
    enum class Why(val word: String) {
        /** No window takes the touch at the point. */
        NO_WINDOW("noWindow"),

        /** None, or two side by side, take text under the point. */
        NO_FIELD("noField"),

        /** No node over the field here has the size of the root the host measured from. */
        NO_ROOT("noRoot"),

        /** The field is not where the host resolved it. */
        OUTSIDE("outside"),
    }

    /** What a fill's tap noted: the field, or why none. */
    sealed class Noted<out T> {
        data class Kept<T>(val field: Under<T>) : Noted<T>()

        data class Empty(val why: Why) : Noted<Nothing>()
    }

    /**
     * What the host asked the note to hold, in pixels `[left, top, right,
     * bottom]`: the field's [box], and [root], the frame of the root of the
     * window the field lay in, from the same read; null from a host that
     * sends none. It is always a whole window: the window root of the
     * accessibility tree, or the window frame the probe puts on each of its
     * roots, never a probe root's own box. A root of part of a window, one
     * row of a list, would match the same-sized root of whichever row lies
     * under the point.
     */
    class Asked(val box: IntArray, val root: IntArray?)

    /**
     * The field under the point in the window [root] (null when no window
     * takes the touch there) that lies where the host resolved it.
     *
     * A window still sliding in, or one whose accessibility frames still
     * carry where it slid from, puts every node of it the same distance off
     * the host's read, the window's own root too. So both frames are taken
     * relative to their window's root, each in its own read: here the
     * outermost node over the field with the size of the host's root, and
     * there the root the host sent. A field that moved inside its window
     * still lies elsewhere relative to the root, and is not noted.
     */
    fun <T> choose(root: Under<T>?, asked: Asked, slack: Int, x: Int, y: Int): Noted<T> {
        if (root == null) return Noted.Empty(Why.NO_WINDOW)
        val chosen = innermost(root) ?: return Noted.Empty(Why.NO_FIELD)
        val box = asked.box
        val hostRoot = asked.root
        if (hostRoot == null || (box[2] <= box[0] && box[3] <= box[1])) {
            return if (inHostBox(chosen.bounds, box, slack, x, y)) Noted.Kept(chosen) else Noted.Empty(Why.OUTSIDE)
        }
        val here = pathTo(root, chosen).firstOrNull { sameSize(it.bounds, hostRoot, slack) }
            ?: return Noted.Empty(Why.NO_ROOT)
        val b = chosen.bounds
        val (dx, dy) = here.bounds.left to here.bounds.top
        val node = HitChain.Box(b.left - dx, b.top - dy, b.right - dx, b.bottom - dy)
        val host = intArrayOf(box[0] - hostRoot[0], box[1] - hostRoot[1], box[2] - hostRoot[0], box[3] - hostRoot[1])
        return if (inHostBox(node, host, slack, x - dx, y - dy)) Noted.Kept(chosen) else Noted.Empty(Why.OUTSIDE)
    }

    private fun sameSize(b: HitChain.Box, r: IntArray, slack: Int): Boolean =
        kotlin.math.abs((b.right - b.left) - (r[2] - r[0])) <= slack &&
            kotlin.math.abs((b.bottom - b.top) - (r[3] - r[1])) <= slack

    /** [from] down to [to], outermost first. */
    private fun <T> pathTo(from: Under<T>, to: Under<T>): List<Under<T>> {
        if (from === to) return listOf(from)
        for (c in from.children) {
            val below = pathTo(c, to)
            if (below.isNotEmpty()) return listOf(from) + below
        }
        return emptyList()
    }

    /** The device log line of a tap's note [number]: kept, or empty and why. */
    fun line(number: Long, noted: Noted<*>): String = when (noted) {
        is Noted.Kept -> "fieldNote=$number note=kept"
        is Noted.Empty -> "fieldNote=$number note=empty why=${noted.why.word}"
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
    fun askedOf(payload: String): RunnerWire.NormRect? = rectOf(payload, "noteField")

    /** The tap's `noteRoot`, `[nx, ny, nw, nh]`: the root the host measured `noteField` from; null when absent. */
    fun rootOf(payload: String): RunnerWire.NormRect? = rectOf(payload, "noteRoot")

    private fun rectOf(payload: String, key: String): RunnerWire.NormRect? {
        val o = org.json.JSONObject(payload)
        if (!o.has(key) || o.isNull(key)) return null
        val a = o.optJSONArray(key)
        val n = (0 until 4).map { a?.opt(it) as? Number }
        if (a == null || a.length() != 4 || n.any { it == null }) {
            throw IllegalArgumentException("$key must be four numbers")
        }
        return RunnerWire.NormRect(n[0]!!.toDouble(), n[1]!!.toDouble(), n[2]!!.toDouble(), n[3]!!.toDouble())
    }
}
