package dev.smix.probe

/**
 * One hosted View, or nothing when nobody has placed it.
 *
 * The two negative cases are different and must stay different:
 *
 * - **not placed** — the toolkit has not given it a position. Any
 *   rectangle would be invented, and an invented rectangle is what a
 *   consumer's `scrollUntilVisible` stopped on and then tapped: a row two
 *   days down the list, reported at a place it had never been.
 * - **placed and clipped away** — it has a position, and none of it shows.
 *   That is a fact worth carrying, with an empty rectangle, exactly as the
 *   accessibility path carries it with `visible=false`.
 */
fun interopNode(
    resourceId: String?,
    contentDescription: String?,
    text: String?,
    hint: String?,
    className: String?,
    layout: Bounds,
    clip: Bounds,
    placed: Boolean,
    focused: Boolean,
    enabled: Boolean,
    children: List<ProbeNode>,
    touch: String? = null,
    selected: Boolean = false,
    checked: Boolean? = null,
    stateDescription: String? = null,
): ProbeNode? {
    if (!placed) return null
    val shown = intersect(layout, clip)
    return ProbeNode(
        id = -1,
        testTag = null,
        resourceId = resourceId,
        text = text,
        hint = hint,
        editableText = null,
        inputText = null,
        contentDescription = contentDescription,
        role = null,
        className = className,
        bounds = layout,
        visibleBounds = shown,
        focused = focused,
        enabled = enabled,
        selected = selected,
        checked = checked,
        visible = shown.right > shown.left && shown.bottom > shown.top,
        actions = emptyList(),
        children = children,
        touch = touch,
        stateDescription = stateDescription,
    )
}

/** The state [said] of an element, or null for one that says none or that [editsText]. */
internal fun stateOf(said: CharSequence?, editsText: () -> Boolean): String? =
    said?.toString()?.ifEmpty { null }?.takeUnless { editsText() }
