// Is the focused field the element the host tapped?
//
// The host names what it tapped by the words its tree gave the element:
// the short resource id, the content description, or, for an element that
// takes no text, its text. The focused node is in the target when it, or
// one of its ancestors, carries those words, or when it is drawn inside a
// node that does. When no node on screen carries them the box decides, and
// only a focused field that overlaps it is the one asked for.

package dev.smix.runner

object FocusInTarget {
    /** What the host tapped; never all three null. */
    data class Tapped(val identifier: String?, val label: String?, val text: String?)

    data class Node(
        val identifier: String?,
        val label: String?,
        val text: String?,
        val type: String,
        val left: Int,
        val top: Int,
        val right: Int,
        val bottom: Int,
        val takesText: Boolean,
    )

    /** The one place a [Node] is made, from what an accessibility node gives. */
    fun nodeOf(
        resourceName: String?,
        description: CharSequence?,
        text: CharSequence?,
        className: CharSequence?,
        left: Int,
        top: Int,
        right: Int,
        bottom: Int,
        takesText: Boolean,
    ): Node = Node(
        identifier = resourceName?.takeIf { it.isNotEmpty() }?.let(TreeWire::shortResourceId),
        label = description?.toString()?.takeIf { it.isNotEmpty() },
        // a field's own text is what was typed into it, never its name
        text = text?.toString()?.takeIf { it.isNotEmpty() && !takesText },
        type = className?.toString() ?: "",
        left = left,
        top = top,
        right = right,
        bottom = bottom,
        takesText = takesText,
    )

    fun byIdentifier(n: Node, t: Tapped): Boolean =
        n.identifier != null && t.identifier != null && n.identifier == t.identifier

    /** A node with an identifier of its own is never compared by its label or words. */
    fun byLabelOrWords(n: Node, t: Tapped): Boolean = when {
        n.identifier != null -> false
        n.label != null -> t.label != null && n.label == t.label
        n.text != null -> t.text != null && n.text == t.text
        else -> false
    }

    /** One walk of every window: the nodes that carry the identifier, and those that carry the label or words. */
    class Carriers(val byIdentifier: List<Node>, val byLabelOrWords: List<Node>)

    /** With an identifier sent and some node holding it, only those count. */
    fun Carriers.which(t: Tapped): List<Node> =
        if (t.identifier != null && byIdentifier.isNotEmpty()) byIdentifier else byLabelOrWords

    /** `[x, y, width, height]` in pixels. */
    fun frameOf(n: Node): List<Int> = listOf(n.left, n.top, n.right - n.left, n.bottom - n.top)

    sealed class Seen {
        object In : Seen()
        data class Elsewhere(val tappedTakesText: Boolean) : Seen()
        object TappedNotSeen : Seen()
    }

    /** [focusedAndAncestors] starts with the focused node; [carriers] is walked at most once. */
    fun decide(focusedAndAncestors: List<Node>, carriers: () -> Carriers, t: Tapped): Seen {
        if (focusedAndAncestors.any { byIdentifier(it, t) }) return Seen.In
        if (t.identifier == null && focusedAndAncestors.any { byLabelOrWords(it, t) }) return Seen.In
        val all = carriers()
        val cs = all.which(t)
        if (cs.isEmpty()) return Seen.TappedNotSeen
        val usesIdentifier = t.identifier != null && all.byIdentifier.isNotEmpty()
        val carries: (Node) -> Boolean = if (usesIdentifier) { n -> byIdentifier(n, t) } else { n -> byLabelOrWords(n, t) }
        if (focusedAndAncestors.any(carries)) return Seen.In
        val f = focusedAndAncestors.first()
        val cx = (f.left + f.right) / 2
        val cy = (f.top + f.bottom) / 2
        if (cs.any { cx >= it.left - 1 && cx <= it.right + 1 && cy >= it.top - 1 && cy <= it.bottom + 1 }) return Seen.In
        return Seen.Elsewhere(cs.any { it.takesText })
    }

    enum class Box { NoBox, InBox, NoFieldInBox, OtherFieldInBox }

    /** The `focusJudged` word of an answer that goes on; null writes no key. */
    fun judgedWord(seen: Seen?, box: Box): String? = when (seen) {
        Seen.In -> "in"
        Seen.TappedNotSeen -> if (box == Box.InBox) "inBox" else null
        is Seen.Elsewhere -> null
        null -> when (box) {
            Box.InBox -> "inBox"
            Box.NoFieldInBox -> "boxHoldsNoField"
            Box.NoBox, Box.OtherFieldInBox -> null
        }
    }

    /** The request's `tapped`; one with none of its three names is a bad request. Unknown keys are ignored. */
    fun tappedOf(req: org.json.JSONObject): Tapped? {
        val o = req.optJSONObject("tapped") ?: return null
        fun name(k: String): String? = if (o.has(k) && !o.isNull(k)) o.getString(k) else null
        val t = Tapped(name("identifier"), name("label"), name("text"))
        if (t.identifier == null && t.label == null && t.text == null) {
            throw IllegalArgumentException("tapped names none of identifier, label and text")
        }
        return t
    }

    /**
     * How long the route waits for the focus: [raw] is the request's
     * `focusBoundMs`. Throws with the sentence a bad request answers.
     */
    fun focusBound(raw: Any?, hasTapped: Boolean, max: Long): Long? {
        if (raw == null) {
            if (hasTapped) throw IllegalArgumentException("focusBoundMs is required with tapped")
            return null
        }
        val ms = when (raw) {
            is Int -> raw.toLong()
            is Long -> raw
            else -> null
        }
        if (ms == null || ms < 0 || ms > max) {
            throw IllegalArgumentException("focusBoundMs must be a whole number of milliseconds from 0 to $max, not $raw")
        }
        return ms
    }

    /**
     * Where the focus is when it is not in what was tapped: from its [Node],
     * never its text. [tappedSeen] is false when the request named what was
     * tapped and no node carries it.
     */
    data class FocusElsewhere(
        val identifier: String,
        val className: String,
        val frame: List<Int>,
        val tappedTakesText: Boolean,
        val tappedSeen: Boolean = true,
    )

    fun elsewhereOf(n: Node, tappedTakesText: Boolean, tappedSeen: Boolean = true): FocusElsewhere =
        FocusElsewhere(n.identifier ?: "", n.type, frameOf(n), tappedTakesText, tappedSeen)

    /**
     * Where the focused node is against the request's box. [editableUnder]
     * is asked only when the focused node misses the box.
     */
    fun boxRule(hasBox: Boolean, holdsPoint: Boolean, editableUnder: () -> Boolean): Box = when {
        !hasBox -> Box.NoBox
        holdsPoint -> Box.InBox
        !editableUnder() -> Box.NoFieldInBox
        else -> Box.OtherFieldInBox
    }

    /**
     * One look at [focused], which is [at]: kept with its word, or where the
     * focus is instead. [seen] is null for a request that named nothing it
     * tapped; [box] is asked only when no node carries what was tapped. With
     * nothing named and nothing that takes text under the box the focused
     * field is kept: a container was tapped and its field is drawn elsewhere.
     */
    fun <T> lookAt(focused: T, at: Node, seen: Seen?, box: () -> Box): Look<T> {
        if (seen is Seen.Elsewhere) return Look(null, null, elsewhereOf(at, seen.tappedTakesText))
        val where = if (seen == Seen.In) Box.NoBox else box()
        val kept = seen == Seen.In || where == Box.InBox || (seen == null && where != Box.OtherFieldInBox)
        if (kept) return Look(focused, judgedWord(seen, where), null)
        return Look(null, null, elsewhereOf(at, where == Box.OtherFieldInBox, tappedSeen = seen == null))
    }

    /** One look for the focus: the node to type into, the `focusJudged` word, or where the focus is instead. */
    data class Look<T>(val node: T?, val judged: String?, val elsewhere: FocusElsewhere?)

    data class Waited<T>(val last: Look<T>, val waitedMs: Long)

    /** Look every 50 ms until a node is given or [boundMs] has passed. */
    fun <T> waitFocus(
        boundMs: Long,
        look: () -> Look<T>,
        nowMs: () -> Long = { android.os.SystemClock.elapsedRealtime() },
        pause: (Long) -> Unit = { Thread.sleep(it) },
    ): Waited<T> {
        val began = nowMs()
        val last = Poll.until(boundMs, 50, { look() }, { it.node != null }, nowMs, pause)
        return Waited(last, nowMs() - began)
    }

    sealed class Next<out T> {
        /** The focus was seen outside what was tapped: nothing is cleared or typed. */
        data class Refuse(val elsewhere: FocusElsewhere, val waitedMs: Long) : Next<Nothing>()
        object NoFocusedField : Next<Nothing>()
        data class GoOn<T>(val node: T, val judged: String?) : Next<T>()
    }

    /** What a route does once the wait for the focus has ended. */
    fun <T> next(w: Waited<T>): Next<T> {
        val node = w.last.node
        if (node != null) return Next.GoOn(node, w.last.judged)
        val elsewhere = w.last.elsewhere ?: return Next.NoFocusedField
        return Next.Refuse(elsewhere, w.waitedMs)
    }
}
