// Is the focused field the element the host tapped?
//
// The host names what it tapped by the words its tree gave the element:
// the short resource id, the content description, or, for an element that
// takes no text, its text. The focused node is in the target when it, or
// one of its ancestors, carries those words, or when it is drawn inside a
// node that does. When no node on screen carries them the box decides, and
// only a focused field that overlaps it is the one asked for. When two or
// more fields go by the name, it tells none of them apart: the focused one
// is the target only when it holds the place of the tap.

package dev.smix.runner

object FocusInTarget {
    /** A place as shares of the display's width and height, as `/tap-at-norm-coord` takes it. */
    data class Point(val nx: Double, val ny: Double)

    /**
     * What the host tapped, its three names never all null, and where, from a
     * host that says it. [shared] is the host's word that its own tree gives
     * the name to more than one element.
     */
    data class Tapped(
        val identifier: String?,
        val label: String?,
        val text: String?,
        val point: Point? = null,
        val shared: Boolean = false,
    )

    /** The place of the tap, in screen pixels. */
    data class Place(val x: Int, val y: Int)

    /** The point the host tapped, or the centre of its box `[left, top, right, bottom]`; null with neither. */
    fun placeOf(point: Point?, width: Int, height: Int, box: IntArray?): Place? = when {
        point != null -> Place(RunnerWire.normToPixel(point.nx, width), RunnerWire.normToPixel(point.ny, height))
        box != null -> Place((box[0] + box[2]) / 2, (box[1] + box[3]) / 2)
        else -> null
    }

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

    /**
     * One walk of every window: the nodes that carry the identifier, those
     * that carry the label or words, and how many fields go by each, as
     * [FocusTally] counts them. [whole] is false when a window or a child
     * could not be fetched and is in no count.
     */
    class Carriers(
        val byIdentifier: List<Node>,
        val byLabelOrWords: List<Node>,
        val identifierFields: Int,
        val labelOrWordsFields: Int,
        val whole: Boolean,
    )

    private fun Carriers.usesIdentifier(t: Tapped): Boolean = t.identifier != null && byIdentifier.isNotEmpty()

    /** With an identifier sent and some node holding it, only those count. */
    fun Carriers.which(t: Tapped): List<Node> = if (usesIdentifier(t)) byIdentifier else byLabelOrWords

    /** How many fields go by the name, by the rule [which] goes by. */
    fun Carriers.fields(t: Tapped): Int = if (usesIdentifier(t)) identifierFields else labelOrWordsFields

    /** `[x, y, width, height]` in pixels. */
    fun frameOf(n: Node): List<Int> = listOf(n.left, n.top, n.right - n.left, n.bottom - n.top)

    /** What [Seen.Several] counted: fields under the name, or elements that carry it over one field or none. */
    enum class Sharing(val word: String) { FIELDS("fields"), ELEMENTS("elements") }

    sealed class Seen {
        object In : Seen()
        data class Elsewhere(val tappedTakesText: Boolean) : Seen()
        object TappedNotSeen : Seen()

        /** [count] of them share the name, so it decides nothing and the place of the tap does. */
        data class Several(val count: Int, val of: Sharing) : Seen()
    }

    /**
     * [focusedAndAncestors] starts with the focused node; [carriers] is
     * walked once. The count of fields only takes a yes away: a window the
     * walk could not fetch leaves the answer the chain and the frame give.
     */
    fun decide(focusedAndAncestors: List<Node>, carriers: () -> Carriers, t: Tapped): Seen {
        val chainCarries = focusedAndAncestors.any { byIdentifier(it, t) || (t.identifier == null && byLabelOrWords(it, t)) }
        val all = carriers()
        // a chain that carries the identifier goes by it, also when the walk could not fetch its window
        val fields = if (focusedAndAncestors.any { byIdentifier(it, t) }) all.identifierFields else all.fields(t)
        if (fields >= 2) return Seen.Several(fields, Sharing.FIELDS)
        if (chainCarries) return Seen.In
        val cs = all.which(t)
        if (cs.isEmpty()) return Seen.TappedNotSeen
        val carries: (Node) -> Boolean = if (all.usesIdentifier(t)) { n -> byIdentifier(n, t) } else { n -> byLabelOrWords(n, t) }
        if (focusedAndAncestors.any(carries)) return Seen.In
        if (cs.size >= 2) return Seen.Several(cs.size, Sharing.ELEMENTS)
        val f = focusedAndAncestors.first()
        val cx = (f.left + f.right) / 2
        val cy = (f.top + f.bottom) / 2
        val only = cs.single()
        val drawnInside = cx >= only.left - 1 && cx <= only.right + 1 && cy >= only.top - 1 && cy <= only.bottom + 1
        return if (drawnInside) Seen.In else Seen.Elsewhere(only.takesText)
    }

    enum class Box { NoBox, InBox, NoFieldInBox, OtherFieldInBox }

    /** The `focusJudged` word of an answer that goes on; null writes no key. */
    fun judgedWord(seen: Seen?, box: Box): String? = when {
        seen == Seen.In -> "in"
        seen is Seen.Elsewhere -> null
        box == Box.InBox -> "inBox"
        else -> null
    }

    /** The request's `tapped`; one with none of its three names is a bad request. Unknown keys are ignored. */
    fun tappedOf(req: org.json.JSONObject): Tapped? {
        val o = req.optJSONObject("tapped") ?: return null
        fun name(k: String): String? = if (o.has(k) && !o.isNull(k)) o.getString(k) else null
        val shared = when (val raw = o.opt("shared")) {
            null, org.json.JSONObject.NULL -> false
            is Boolean -> raw
            else -> throw IllegalArgumentException("tapped.shared must be true or false, not $raw")
        }
        val t = Tapped(name("identifier"), name("label"), name("text"), pointOf(o), shared)
        if (t.identifier == null && t.label == null && t.text == null) {
            throw IllegalArgumentException("tapped names none of identifier, label and text")
        }
        return t
    }

    /**
     * `tapped.point`, `[nx, ny]`, or null when absent. A place past an edge
     * is taken to the edge by [placeOf], as the tap itself took it.
     */
    private fun pointOf(tapped: org.json.JSONObject): Point? {
        if (!tapped.has("point") || tapped.isNull("point")) return null
        val pair = tapped.optJSONArray("point")
        val x = pair?.opt(0) as? Number
        val y = pair?.opt(1) as? Number
        if (pair == null || pair.length() != 2 || x == null || y == null) {
            throw IllegalArgumentException("tapped.point must be two numbers")
        }
        return Point(x.toDouble(), y.toDouble())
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

    /** The name is shared by [count], and the focused field does not hold the place of the tap, or ([hasPlace] false) none was sent. */
    data class Shared(val count: Int, val of: Sharing, val hasPlace: Boolean)

    /**
     * Where the focus is when it is not in what was tapped: from its [Node],
     * never its text. [tappedSeen] is false when the request named what was
     * tapped and no node carries it; [shared] is set when the name was shared
     * and the place decided.
     */
    data class FocusElsewhere(
        val identifier: String,
        val className: String,
        val frame: List<Int>,
        val tappedTakesText: Boolean,
        val tappedSeen: Boolean = true,
        val shared: Shared? = null,
        /** The tap reached no field and the focus came to this one after it, and stayed. */
        val arrivedAfterTap: Boolean = false,
    )

    fun elsewhereOf(n: Node, tappedTakesText: Boolean, tappedSeen: Boolean = true, shared: Shared? = null): FocusElsewhere =
        FocusElsewhere(n.identifier ?: "", n.type, frameOf(n), tappedTakesText, tappedSeen, shared)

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
     * tapped; [box] is asked only when no node carries what was tapped. A
     * request that named nothing and sent no box keeps the focused field;
     * one with a box keeps it only when it lies in the box. For a shared
     * name [place] alone decides: overlapping the box admits a neighbour.
     */
    fun <T> lookAt(focused: T, at: Node, seen: Seen?, place: Place?, box: () -> Box): Look<T> {
        if (seen is Seen.Elsewhere) return Look(null, null, elsewhereOf(at, seen.tappedTakesText))
        if (seen is Seen.Several) {
            val holds = place != null && RunnerWire.nodeHoldsPoint(at.left, at.top, at.right, at.bottom, place.x, place.y)
            if (holds) return Look(focused, judgedWord(seen, Box.InBox), null)
            return Look(null, null, elsewhereOf(at, true, shared = Shared(seen.count, seen.of, place != null)))
        }
        val where = if (seen == Seen.In) Box.NoBox else box()
        val kept = seen == Seen.In || where == Box.InBox || (seen == null && where == Box.NoBox)
        if (kept) return Look(focused, judgedWord(seen, where), null)
        return Look(null, null, elsewhereOf(at, where == Box.OtherFieldInBox, tappedSeen = seen == null))
    }

    /** One look for the focus: the node to type into, the `focusJudged` word, or where the focus is instead. */
    data class Look<T>(val node: T?, val judged: String?, val elsewhere: FocusElsewhere?)

    data class Waited<T>(val last: Look<T>, val waitedMs: Long)

    /**
     * Look every 50 ms until a node is given, the focus is seen to have come
     * after the tap to a field the tap did not reach, or [boundMs] has passed.
     * [look] is given the milliseconds left when it began, 0 at the bound.
     */
    fun <T> waitFocus(
        boundMs: Long,
        look: (leftMs: Long) -> Look<T>,
        nowMs: () -> Long = { android.os.SystemClock.elapsedRealtime() },
        pause: (Long) -> Unit = { Thread.sleep(it) },
    ): Waited<T> {
        val began = nowMs()
        val last = Poll.until(boundMs, 50, look, { it.node != null || it.elsewhere?.arrivedAfterTap == true }, nowMs, pause)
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
