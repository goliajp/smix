package dev.smix.probe

import android.annotation.SuppressLint
import android.graphics.Rect
import android.os.Build
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.webkit.WebView

/**
 * The elements a View draws itself and describes only to accessibility: the
 * bars of a chart, the days of a calendar, whatever an
 * `AccessibilityNodeProvider` (`ExploreByTouchHelper` is one) answers with.
 *
 * No View stands behind any of them, so a walk of child Views ends at the
 * one that draws them while the accessibility reader lists every one. They
 * are read here in the app's process, through the query a View's own node
 * answers once it is allowed to from the app (API 34).
 */

/** What a provider says about one of its nodes. */
class VirtualInfo(
    val resourceName: String? = null,
    contentDescription: String? = null,
    text: String? = null,
    hint: String? = null,
    val className: String? = null,
    val focused: Boolean = false,
    val enabled: Boolean = true,
    val selected: Boolean = false,
    /** On or off for a node that can be checked; null for one that cannot. */
    val checked: Boolean? = null,
    /** Relative to the node it sits in; null when the provider gave none. */
    val inParent: Bounds? = null,
    /** On the screen, perhaps already cut to what shows; null when it gave none. */
    val onScreen: Bounds? = null,
    private val password: Boolean = false,
    stateDescription: String? = null,
    editable: Boolean = false,
    val children: List<VirtualInfo> = emptyList(),
) {
    val contentDescription = shown(contentDescription)
    val text = shown(text)
    val hint = shown(hint)
    val stateDescription = stateOf(stateDescription) { editable || password }

    /** A provider may answer with the characters its password field hides. */
    private fun shown(said: String?) = if (password) said?.let { "•".repeat(it.length) } else said
}

/**
 * One virtual node, or nothing when its provider says nowhere it is.
 *
 * [parentLeft] and [parentTop] are where its parent's coordinates start on
 * the screen, and [hostClip] is the part of the host View that shows.
 *
 * Its `touch` is [Touch.THROUGH]: it takes no touch itself, the View that
 * draws it does.
 */
fun virtualNode(info: VirtualInfo, parentLeft: Int, parentTop: Int, hostClip: Bounds): ProbeNode? {
    val placed = info.inParent?.let {
        Bounds(parentLeft + it.left, parentTop + it.top, parentLeft + it.right, parentTop + it.bottom)
    }
    val onScreen = info.onScreen
    // The two disagree when the provider measured from another node than the
    // one it was listed under; the one on the screen needs no such node.
    val layout = when {
        placed == null -> onScreen ?: return null
        onScreen == null || intersect(placed, onScreen) == onScreen -> placed
        else -> onScreen
    }
    return interopNode(
        resourceId = info.resourceName?.ifEmpty { null }?.let(::shortResourceName),
        contentDescription = info.contentDescription?.ifEmpty { null },
        text = info.text?.ifEmpty { null },
        hint = info.hint?.ifEmpty { null },
        className = info.className?.ifEmpty { null } ?: "android.view.View",
        layout = layout,
        clip = if (onScreen == null) hostClip else intersect(hostClip, onScreen),
        placed = true,
        focused = info.focused,
        enabled = info.enabled,
        selected = info.selected,
        checked = info.checked,
        children = info.children.mapNotNull { virtualNode(it, layout.left, layout.top, hostClip) },
        touch = Touch.THROUGH,
        stateDescription = info.stateDescription,
    )?.copy(virtual = true)
}

/**
 * A View's children as the probe lists them, bottom first. The virtual ones
 * are part of what the View draws itself, so its child Views lie over them
 * and take a touch before it does.
 *
 * A provider may answer for a child View with a node of its own, as
 * `NumberPicker` does for the field inside it: the same id over the same
 * place, if not the same edges. The View is the one kept, since it is what
 * takes the touch.
 */
fun hostChildren(virtual: List<ProbeNode>, views: List<ProbeNode>): List<ProbeNode> {
    if (virtual.isEmpty()) return views
    return virtual.filterNot { n -> n.resourceId != null && views.any { it.standsIn(n) } } + views
}

/** Whether this View, or one inside it, is the one [virtual] answers for. */
private fun ProbeNode.standsIn(virtual: ProbeNode): Boolean {
    val shared = intersect(bounds, virtual.bounds)
    return (resourceId == virtual.resourceId && shared.right > shared.left) ||
        children.any { it.standsIn(virtual) }
}

/** Why this device's virtual nodes are not in the tree, or null when they are. */
fun virtualNodesUnread(sdk: Int): String? =
    if (sdk >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
        null
    } else {
        "virtual accessibility nodes are not read on API $sdk; it takes API 34"
    }

/** The virtual nodes of [v], whose rectangle is [layout] and of which [clip] shows. */
internal fun virtualNodes(v: View, layout: Bounds, clip: Bounds): List<ProbeNode> {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return emptyList()
    // Asked for its provider, a WebView starts building a tree of its page.
    if (v is WebView || v.accessibilityNodeProvider == null) return emptyList()
    // Compose's nodes are read from its semantics.
    if (isComposeOwned(v.javaClass.name, composeUiPackage())) return emptyList()
    val host = v.createAccessibilityNodeInfo() ?: return emptyList()
    host.setQueryFromAppProcessEnabled(v, true)
    // A provider may list child Views beside its own nodes, and the walk of
    // Views has those; two nodes are equal when they stand for one element.
    val seen = hashSetOf(host)
    addViewsUnder(v, seen)
    return childrenOf(host, seen)
        .mapNotNull { virtualNode(it, layout.left - v.scrollX, layout.top - v.scrollY, clip) }
}

private fun addViewsUnder(v: View, into: MutableSet<AccessibilityNodeInfo>) {
    if (v !is ViewGroup) return
    for (i in 0 until v.childCount) {
        val child = v.getChildAt(i) ?: continue
        into.add(AccessibilityNodeInfo(child))
        addViewsUnder(child, into)
    }
}

// no prefetch is the empty set of FLAG_PREFETCH_* flags; the SDK names no constant for it
@SuppressLint("WrongConstant")
private fun childrenOf(node: AccessibilityNodeInfo, seen: MutableSet<AccessibilityNodeInfo>): List<VirtualInfo> =
    (0 until node.childCount).mapNotNull { i ->
        node.getChild(i, NO_PREFETCH)?.takeIf(seen::add)?.let { read(it, seen) }
    }

private fun read(node: AccessibilityNodeInfo, seen: MutableSet<AccessibilityNodeInfo>): VirtualInfo {
    val inParent = Rect()
    @Suppress("DEPRECATION") // the only rectangle most providers set
    node.getBoundsInParent(inParent)
    val onScreen = Rect()
    node.getBoundsInScreen(onScreen)
    return VirtualInfo(
        resourceName = node.viewIdResourceName,
        contentDescription = node.contentDescription?.toString(),
        text = if (node.isShowingHintText) null else node.text?.toString(),
        hint = node.hintText?.toString(),
        className = node.className?.toString(),
        focused = node.isFocused,
        enabled = node.isEnabled,
        selected = node.isSelected,
        checked = if (node.isCheckable) node.isChecked else null,
        inParent = inParent.boundsOrNull(),
        onScreen = onScreen.boundsOrNull(),
        password = node.isPassword,
        stateDescription = node.stateDescription?.toString(),
        editable = node.isEditable,
        children = childrenOf(node, seen),
    )
}

private fun Rect.boundsOrNull(): Bounds? =
    if (right > left && bottom > top) Bounds(left, top, right, bottom) else null

private const val NO_PREFETCH = 0
