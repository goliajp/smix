package dev.smix.runner

import android.graphics.Rect
import android.view.accessibility.AccessibilityNodeInfo

/// The one note the runner keeps of what a fill's tap reached, under its
/// number. A later tap that asks for a note replaces it; a number the runner
/// does not hold is read as no note.
class FieldNotes {
    sealed class Held {
        /// The field under the tap, and what it read then.
        class Field(val node: AccessibilityNodeInfo, var seen: FieldNote.Seen) : Held()

        /// No one field under the tap; the node that held the focus then.
        class NoField(val focusedBefore: AccessibilityNodeInfo?) : Held()
    }

    private var number = 0L
    private var held: Held? = null

    @Synchronized
    fun keep(h: Held): Long {
        number += 1
        held = h
        return number
    }

    @Synchronized
    fun of(n: Long?): Held? = if (n != null && n == number) held else null

    /// After this runner's own clear of [cleared], the noted field reads what the clear left.
    @Synchronized
    fun afterClear(n: Long?, cleared: AccessibilityNodeInfo) {
        val field = of(n) as? Held.Field ?: return
        if (field.node != cleared || !cleared.refresh()) return
        field.seen = field.seen.copy(text = FieldText.held(cleared.text, cleared.isShowingHintText))
    }
}

/// What a fill's tap reached at `(x, y)`, read before the touch: the
/// innermost node that takes text in the topmost window whose touchable area
/// holds the point, descending only into children whose bounds hold it. It
/// is noted when it lies in the host's box [boxPx] within [slack]; otherwise
/// the note says no field, with the node that held the focus at that moment.
internal fun SmixHttpServer.noteFieldAt(x: Int, y: Int, boxPx: IntArray, slack: Int): FieldNotes.Held {
    val windows = instrumentation.automation.windows.map { FieldNote.Window(it.layer, HitReader.touchRects(it), it) }
    val top = FieldNote.topmost(windows, x, y)?.ref
    val root = top?.root
    val chosen = root?.let { underPoint(it, x, y) }?.let { FieldNote.innermost(it) }
    if (chosen != null && FieldNote.inHostBox(chosen.bounds, boxPx, slack, x, y)) {
        return FieldNotes.Held.Field(chosen.ref, seenOf(chosen.ref))
    }
    val focused = instrumentation.automation.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)
    return FieldNotes.Held.NoField(focused)
}

/// [n] and those of its descendants whose bounds hold the point, each refreshed.
private fun underPoint(n: AccessibilityNodeInfo, x: Int, y: Int): FieldNote.Under<AccessibilityNodeInfo> {
    n.refresh()
    val r = Rect()
    n.getBoundsInScreen(r)
    val kids = mutableListOf<FieldNote.Under<AccessibilityNodeInfo>>()
    for (i in 0 until n.childCount) {
        val c = n.getChild(i) ?: continue
        val cr = Rect()
        c.getBoundsInScreen(cr)
        if (cr.contains(x, y)) kids.add(underPoint(c, x, y))
    }
    return FieldNote.Under(n, HitChain.Box(r.left, r.top, r.right, r.bottom), n.isEditable || n.canTakeText(), kids)
}

/// What the note keeps of [n], and what a look reads of it again.
internal fun seenOf(n: AccessibilityNodeInfo): FieldNote.Seen = FieldNote.Seen(
    identifier = n.viewIdResourceName,
    label = n.contentDescription?.toString(),
    className = n.className?.toString(),
    hint = n.hintText?.toString(),
    text = FieldText.held(n.text, n.isShowingHintText),
    position = positionOf(n),
)

/// A Compose node is told by its extra data; for a view, the row and column
/// of its nearest ancestor-or-self with one, and whether a collection above
/// it gives none.
private fun positionOf(n: AccessibilityNodeInfo): FieldNote.Position {
    if (n.availableExtraData.contains(FieldNote.COMPOSE_EXTRA)) return FieldNote.Position.Compose
    var at: AccessibilityNodeInfo? = n
    while (at != null) {
        val item = at.collectionItemInfo
        if (item != null) return FieldNote.Position.View(item.rowIndex to item.columnIndex, false)
        if (at !== n && at.collectionInfo != null) return FieldNote.Position.View(null, true)
        val up = at.parent
        up?.refresh()
        at = up
    }
    return FieldNote.Position.View(null, false)
}

/// Whether [focused] is still the node [held] noted, by every guard.
internal fun stillNoted(held: FieldNotes.Held?, focused: AccessibilityNodeInfo): Boolean {
    val field = held as? FieldNotes.Held.Field ?: return false
    if (field.node != focused || !focused.refresh()) return false
    return FieldNote.same(field.seen, seenOf(focused))
}

/// The note as a look takes it.
internal fun lookNoteOf(held: FieldNotes.Held?): FocusLook.Note<AccessibilityNodeInfo>? = when (held) {
    is FieldNotes.Held.Field -> FocusLook.Note.Field(held.node)
    is FieldNotes.Held.NoField -> FocusLook.Note.NoField(held.focusedBefore)
    null -> null
}
