// One look for the focus, over what the route reads of the screen, and the
// line it writes in the device log.
//
// A walk of the windows is what a look costs, so a look makes one only when
// nothing cheaper answers: the field the request already went on with, the
// field the tap was noted to reach, a field that carries the name and holds
// the place of the tap, and a refusal the look before gave about the same
// node standing as it stood. A look begun at the bound always walks, so a
// refusal is from a walk of that moment.

package dev.smix.runner

import dev.smix.runner.FocusInTarget.Look
import dev.smix.runner.FocusInTarget.Node
import dev.smix.runner.FocusInTarget.Tapped

object FocusLook {
    /**
     * What a look may read: the focused node itself, it and its ancestors,
     * the walk of the windows, the box, and whether a node is still the one
     * the tap noted by every guard the note keeps.
     */
    class Reads<T>(
        val node: (T) -> Node,
        val chain: (T, Tapped) -> List<Node>,
        val carriers: (Tapped) -> FocusInTarget.Carriers,
        val box: (T) -> FocusInTarget.Box,
        val noted: (T) -> Boolean = { false },
    )

    /** What the tap of this request noted under its point. */
    sealed class Note<out T> {
        /** The field the tap reached, the one the host resolved. */
        data class Field<T>(val node: T) : Note<T>()

        /** No one field was under the point; [focusedBefore] held the focus at that moment. */
        data class NoField<T>(val focusedBefore: T?) : Note<T>()
    }

    /**
     * What one request asks of every look. [accepted] is the field an earlier
     * look of the request went on with; [box] is the host's box in pixels.
     */
    class Request<T>(
        val tapped: Tapped?,
        val place: FocusInTarget.Place?,
        val box: IntArray? = null,
        val accepted: FocusInTarget.Next.GoOn<T>? = null,
        val note: Note<T>? = null,
    )

    /** What the looks of one request keep from one look to the next. */
    class Memory<T> {
        internal var refused: Judged<T>? = null
        internal var arrived: Pair<T, Node>? = null
    }

    /** A look that walked and was refused: the node, where it stood, and whether its chain carried the name. */
    internal class Judged<T>(val node: T, val at: Node, val chainCarries: Boolean, val look: Look<T>)

    /** Why a look answered as it did without a walk; [WALK] for one that walked or needed none. */
    enum class Why(val word: String) { WALK("-"), PLACE("place"), AGAIN("again"), SAME("same"), NOTE("note") }

    data class Looked<T>(val look: Look<T>, val why: Why)

    /**
     * One look at [focused], null when no field holds the focus, begun with
     * [leftMs] of the request's bound left.
     */
    fun <T : Any> look(focused: T?, leftMs: Long, req: Request<T>, memory: Memory<T>, reads: Reads<T>): Looked<T> {
        if (focused == null) {
            memory.arrived = null
            return Looked(Look(null, null, null), Why.WALK)
        }
        val accepted = req.accepted
        if (accepted != null && focused == accepted.node) return Looked(Look(focused, accepted.judged, null), Why.AGAIN)
        val at = reads.node(focused)
        val arrived = arrivedAfterTap(focused, at, req)
        val second = arrived && memory.arrived?.let { (n, was) -> n == focused && sameBounds(was, at) } == true
        memory.arrived = if (arrived) focused to at else null
        val judged = judge(focused, at, leftMs, req, memory, reads)
        val elsewhere = judged.look.elsewhere
        // a refusal only comes sooner; a yes is never made here
        if (second && judged.look.node == null && elsewhere != null) {
            return Looked(Look(null, null, elsewhere.copy(arrivedAfterTap = true)), judged.why)
        }
        return judged
    }

    /** [look] for a request that sends no box and no note, alone: as the first look of it. */
    fun <T : Any> look(
        focused: T?,
        tapped: Tapped?,
        place: FocusInTarget.Place?,
        accepted: FocusInTarget.Next.GoOn<T>?,
        reads: Reads<T>,
    ): Look<T> = look(focused, 1, Request(tapped, place, null, accepted), Memory(), reads).look

    private fun <T : Any> judge(focused: T, at: Node, leftMs: Long, req: Request<T>, memory: Memory<T>, reads: Reads<T>): Looked<T> {
        val t = req.tapped
        val note = req.note
        val chain by lazy { t?.let { reads.chain(focused, it) } ?: emptyList() }
        val carries by lazy { t != null && chainCarries(chain, t) }
        if (note is Note.Field && focused == note.node && reads.noted(focused)) {
            if (t == null) return Looked(Look(focused, "inBox", null), Why.NOTE)
            if (carries) return Looked(Look(focused, wordOf(t), null), Why.NOTE)
        }
        if (t == null) return Looked(FocusInTarget.lookAt(focused, at, null, req.place) { reads.box(focused) }, Why.WALK)
        val place = req.place
        if (carries && place != null && RunnerWire.nodeHoldsPoint(at.left, at.top, at.right, at.bottom, place.x, place.y)) {
            return Looked(Look(focused, wordOf(t), null), Why.PLACE)
        }
        val last = memory.refused
        if (leftMs > 0 && last != null && last.node == focused && sameBounds(last.at, at) && last.chainCarries == carries) {
            return Looked(last.look, Why.SAME)
        }
        val seen = FocusInTarget.decide(chain, { reads.carriers(t) }, t)
        val look = FocusInTarget.lookAt(focused, at, seen, place) { reads.box(focused) }
        memory.refused = if (look.node == null) Judged(focused, at, carries, look) else null
        return Looked(look, Why.WALK)
    }

    /** The test [FocusInTarget.decide] makes of the chain: the identifier, or with none sent the label or words. */
    fun chainCarries(chain: List<Node>, t: Tapped): Boolean =
        chain.any { FocusInTarget.byIdentifier(it, t) || (t.identifier == null && FocusInTarget.byLabelOrWords(it, t)) }

    private fun wordOf(t: Tapped): String = if (t.shared) "inBox" else "in"

    private fun sameBounds(a: Node, b: Node): Boolean =
        a.left == b.left && a.top == b.top && a.right == b.right && a.bottom == b.bottom

    /**
     * The tap reached no field, and the focus is now in a node that did not
     * hold it at the tap, neither at the place nor over the box.
     */
    private fun <T : Any> arrivedAfterTap(focused: T, at: Node, req: Request<T>): Boolean {
        val note = req.note as? Note.NoField ?: return false
        if (focused == note.focusedBefore) return false
        val place = req.place
        if (place != null && RunnerWire.nodeHoldsPoint(at.left, at.top, at.right, at.bottom, place.x, place.y)) return false
        val box = req.box
        return box == null || !RunnerWire.boxesOverlap(at.left, at.top, at.right, at.bottom, box[0], box[1], box[2], box[3])
    }

    /** The word of [look]; `-` for a field kept without being judged, the request having named nothing. */
    fun word(look: Look<*>): String {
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
    fun line(ms: Long, walkMs: Long?, walked: FocusInTarget.Carriers?, look: Look<*>, why: Why = Why.WALK): String {
        val count = when (walked?.whole) {
            null -> "-"
            true -> "full"
            false -> "partial"
        }
        return "smix-runner: fill-focus-look ms=$ms walkMs=${walkMs ?: "-"} seen=${word(look)} count=$count why=${why.word}"
    }
}
