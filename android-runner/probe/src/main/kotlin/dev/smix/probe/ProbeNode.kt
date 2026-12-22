package dev.smix.probe

/**
 * One semantics node, flattened to the fields smix asks about.
 *
 * The split is deliberate: pulling this out of Compose needs a device, and
 * turning it into the wire needs nothing. Keeping the second half a pure
 * function is what lets the shape of the wire be judged without an
 * emulator — and the wire's shape is where the defects have been.
 *
 * `editableText` and `inputText` are both here because they differ, and
 * the first draft of this file assumed they did not. On a masked field
 * `editableText` reads back `•••••••••` — Compose applies the visual
 * transformation before it reaches semantics, so it is NOT the untouched
 * value, and a predicate comparing it with what was typed asks a question
 * the field cannot answer. That verdict blocked a consumer's entire
 * Android suite at 6.4.0, and reading semantics instead of accessibility
 * does not by itself fix it. `inputText` is the one that does: measured
 * on the fixture, `s3cret-99` typed in reads back as `s3cret-99` there and
 * as nine bullets in `editableText`.
 */
data class ProbeNode(
    val id: Int,
    val testTag: String?,
    /// A hosted View's own id, short form, the way the accessibility path
    /// spells it. Null for a Compose node, which has a `testTag` instead —
    /// the two are different things and one field for both would make a
    /// selector unable to say which it meant.
    val resourceId: String?,
    val text: String?,
    /// A field's hint: what it shows while it holds nothing. Not its
    /// text — the accessibility reader carries the same thing as
    /// placeholderValue, and a hint read as content is characters a clear
    /// can never remove.
    val hint: String?,
    val editableText: String?,
    val inputText: String?,
    val contentDescription: String?,
    val role: String?,
    /// The View's class, for a hosted View. The host turns a class into a
    /// role, as it already does for the accessibility path — the table
    /// that does it stays in one place rather than being copied here.
    val className: String?,
    /// What the node occupies on screen, whether or not a scroll
    /// container or the screen edge hides part of it.
    ///
    /// Not the same question as `visibleBounds`, and one rectangle
    /// cannot answer both: "how much of this can be seen" divides the
    /// part inside the frame by the part that could ever be inside it,
    /// so a rectangle already clipped to the frame reads as fully
    /// visible however little of it shows.
    val bounds: Bounds,
    /// The part of `bounds` that actually shows. Empty when a placed
    /// node is clipped away entirely — `visible` is false then too.
    val visibleBounds: Bounds,
    val focused: Boolean,
    val enabled: Boolean,
    /// Whether any of it shows. False for a node that is placed and
    /// entirely clipped away — which is not the same as a node nobody
    /// placed, and that one is absent rather than false.
    val visible: Boolean,
    val actions: List<String>,
    val children: List<ProbeNode>,
    /// On a window's root only: whether that window takes every touch on
    /// the screen, inside its bounds or not — focusable and without
    /// `FLAG_NOT_TOUCH_MODAL`, as a dialog is. What stands below it cannot
    /// be reached. Null on every other node.
    val modal: Boolean? = null,
    /// Whether a touch at the node stops there: `takes`, `through` or
    /// `maybe` (see [Touch]). Null where nobody read it.
    val touch: String? = null,
    /// The selected one of its group (a tab, a segment).
    val selected: Boolean = false,
    /// On or off for a node that can be checked; null for one that cannot.
    val checked: Boolean? = null,
    /// Drawn by the View it sits under and known only to accessibility: no
    /// View stands behind it (see [virtualNode]).
    val virtual: Boolean = false,
    /// On a window's root only: the frame of the window the root is drawn
    /// in, where its root View is drawn — moved up by a pan as the nodes'
    /// bounds are — at the root View's size (see [drawnFrame]). A Compose root can be one row of a list or sit below
    /// an app bar; every root of one window carries the same frame. Null on
    /// every other node.
    val window: Bounds? = null,
    /// Whether the node's place in its parent's list is where it is drawn.
    /// False for a hosted View and for each node it was put under:
    /// which one holds it is read from rectangles, so what Compose draws
    /// before or after it is not known (see [HostedNesting]).
    val placeIsDrawn: Boolean = true,
    /// What the node says of its state in words ("On", "3 of 5"). Null for
    /// a hosted text field, whose words are what it holds.
    val stateDescription: String? = null,
)

data class Bounds(val left: Int, val top: Int, val right: Int, val bottom: Int)

/** The semantics tree as smix's wire spells it.
 *
 * Hand-rolled rather than a serialization library: this module is
 * `debugImplementation` in somebody else's app, and a dependency it brings
 * along is a dependency they did not choose. The shape is small and the
 * test above is what holds it.
 */
fun List<ProbeNode>.toWireJson(): String =
    joinToString(prefix = "[", separator = ",", postfix = "]") { it.toJson(null) }

/** Children bottom first, each with its place, from 1, where that is known. */
private fun childrenJson(children: List<ProbeNode>): String =
    children.withIndex().joinToString(prefix = "[", separator = ",", postfix = "]") { (i, child) ->
        child.toJson((i + 1).takeIf { child.placeIsDrawn && !child.virtual })
    }

private fun ProbeNode.toJson(drawingOrder: Int?): String = buildString {
    append("{\"id\":").append(id)
    appendField("testTag", testTag)
    appendField("resourceId", resourceId)
    appendField("text", text)
    appendField("hint", hint)
    appendField("editableText", editableText)
    appendField("inputText", inputText)
    appendField("contentDescription", contentDescription)
    appendField("role", role)
    appendField("className", className)
    append(",\"bounds\":[")
        .append(bounds.left).append(',').append(bounds.top).append(',')
        .append(bounds.right).append(',').append(bounds.bottom).append(']')
    append(",\"visibleBounds\":[")
        .append(visibleBounds.left).append(',').append(visibleBounds.top).append(',')
        .append(visibleBounds.right).append(',').append(visibleBounds.bottom).append(']')
    append(",\"focused\":").append(focused)
    append(",\"enabled\":").append(enabled)
    append(",\"selected\":").append(selected)
    if (checked != null) append(",\"checked\":").append(checked)
    append(",\"visible\":").append(visible)
    append(",\"actions\":")
        .append(actions.joinToString(prefix = "[", separator = ",", postfix = "]") { it.quoted() })
    append(",\"children\":").append(childrenJson(children))
    if (modal != null) append(",\"modal\":").append(modal)
    if (window != null) {
        append(",\"windowFrame\":[")
            .append(window.left).append(',').append(window.top).append(',')
            .append(window.right).append(',').append(window.bottom).append(']')
    }
    appendField("touch", touch)
    if (drawingOrder != null) append(",\"drawingOrder\":").append(drawingOrder)
    appendField("stateDescription", stateDescription)
    if (virtual) append(",\"virtual\":true")
    append('}')
}

private fun StringBuilder.appendField(name: String, value: String?) {
    if (value != null) append(",\"").append(name).append("\":").append(value.quoted())
}

/** JSON string escaping. Control characters go out as \uXXXX. */
private fun String.quoted(): String = buildString(length + 2) {
    append('"')
    for (c in this@quoted) when {
        c == '"' -> append("\\\"")
        c == '\\' -> append("\\\\")
        c == '\n' -> append("\\n")
        c == '\r' -> append("\\r")
        c == '\t' -> append("\\t")
        c < ' ' -> append("\\u%04x".format(c.code))
        else -> append(c)
    }
    append('"')
}
