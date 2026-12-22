package dev.smix.probe

import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsConfiguration
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.AnnotatedString

/**
 * One placed semantics node, and the placed nodes below it.
 *
 * [windowWidth] and [windowHeight] are the size of the window the node is
 * in; where that window is comes from each node's own two positions.
 */
internal fun SemanticsNode.toProbeNode(windowWidth: Int, windowHeight: Int): ProbeNode? {
    // A node nobody has placed has no position, and reporting one means
    // inventing it. A `LazyColumn` composes rows ahead of the ones it
    // shows; `children` hands them over (it filters on attached and
    // deactivated, not on placed — bytecode, Compose 1.9.3), and their
    // coordinates are from wherever the layout last considered putting
    // them. A consumer's `scrollUntilVisible` stopped on one of those and
    // the tap that followed landed on the filter chips.
    if (!layoutInfo.isPlaced) return null
    val c = config
    // Screen coordinates, not `boundsInWindow`.
    //
    // A dialog composes into its OWN window, and `boundsInWindow` is
    // relative to whichever window the node is in — so the fixture's dialog
    // reported itself at y=0 and the status bar's clock landed geometrically
    // "inside" it. Anything that compares two roots, or turns a node into a
    // tap, needs one coordinate space, and the only one shared across
    // windows is the screen's.
    val origin = positionOnScreen
    val dimensions = size
    val left = origin.x.toInt()
    val top = origin.y.toInt()
    val layout = Bounds(left, top, left + dimensions.width, top + dimensions.height)
    // The window's origin on screen, from this node's own two positions.
    val inWindow = positionInWindow
    val clipped = boundsInWindow
    val windowLeft = (origin.x - inWindow.x).toInt()
    val windowTop = (origin.y - inWindow.y).toInt()
    val shown = visibleScreenRect(
        layoutOnScreen = layout,
        clippedInWindow = Bounds(
            clipped.left.toInt(),
            clipped.top.toInt(),
            clipped.right.toInt(),
            clipped.bottom.toInt(),
        ),
        window = Bounds(windowLeft, windowTop, windowLeft + windowWidth, windowTop + windowHeight),
    )
    // What the node will accept, rather than what a toolkit says it is.
    // `isEditable` is a claim; taking SetText is a fact.
    val actions = c.mapNotNull { entry ->
        entry.key.name.takeIf { entry.value is androidx.compose.ui.semantics.AccessibilityAction<*> }
    }.sorted()
    // Compose's own accessibility mapping, so both readers say the same:
    // a selectable tab is selected, any other selectable is checked, and
    // an indeterminate toggle is not checked
    val isTab = c.getOrElseNullable(SemanticsProperties.Role) { null } == Role.Tab
    val selected = c.getOrElseNullable(SemanticsProperties.Selected) { null }
    return ProbeNode(
        id = id,
        testTag = c.getOrElseNullable(SemanticsProperties.TestTag) { null },
        resourceId = null,
        // A label's text is a list because a node can carry several runs.
        text = c.getOrElseNullable(SemanticsProperties.Text) { null }
            ?.joinToString("") { it.text }
            ?.ifEmpty { null },
        // Compose semantics has no hint property to read.
        hint = null,
        // What a field actually holds. The accessibility projection cannot
        // report this on a masked field — it gives one bullet per character
        // and the characters nowhere.
        editableText = c.getOrElseNullable(SemanticsProperties.EditableText) { null }
            ?.let(AnnotatedString::toString),
        inputText = c.getOrElseNullable(SemanticsProperties.InputText) { null }
            ?.let(AnnotatedString::toString),
        contentDescription = c.getOrElseNullable(SemanticsProperties.ContentDescription) { null }
            ?.joinToString(", ")
            ?.ifEmpty { null },
        role = c.getOrElseNullable(SemanticsProperties.Role) { null }?.toString(),
        className = null,
        bounds = layout,
        visibleBounds = shown,
        // Compose keeps focus in its own semantics layer. Asking the
        // accessibility side instead is the wrong instrument, and reading
        // it as "nothing has focus" cost a consumer their whole suite.
        focused = c.getOrElseNullable(SemanticsProperties.Focused) { false } ?: false,
        enabled = !c.contains(SemanticsProperties.Disabled),
        selected = selected == true && isTab,
        checked = c.getOrElseNullable(SemanticsProperties.ToggleableState) { null }
            ?.let { it == ToggleableState.On }
            ?: selected?.takeUnless { isTab },
        visible = shown.right > shown.left && shown.bottom > shown.top,
        actions = actions,
        children = children.mapNotNull { it.toProbeNode(windowWidth, windowHeight) },
        touch = Touch.ofCompose(Touch.hasPointerInput(layoutInfo)),
        stateDescription = c.stateDescription(),
    )
}

/** The state the app gave the node in words, also on a field: the host leaves it out there. */
internal fun SemanticsConfiguration.stateDescription(): String? =
    getOrElseNullable(SemanticsProperties.StateDescription) { null }?.ifEmpty { null }
