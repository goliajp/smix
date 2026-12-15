package dev.smix.runner

import android.graphics.Rect
import android.view.accessibility.AccessibilityNodeInfo

/// The focused editable node, waited for rather than sampled.
///
/// The last look has no node when none appears in time, and says where
/// the focus was when it was outside what was tapped. The caller recycles.
///
/// `refresh()` before reading `isEditable`, for the reason
/// `nodeToJson` already gives: a node handed out by the framework
/// carries the fields it had when it was fetched, and a Compose
/// field that has just taken focus is exactly the case where those
/// are out of date. Without it this reported "no editable field had
/// focus" for two seconds about a field the tree showed as focused
/// in the same instant — the two reads disagreed because only one
/// of them was current.
/// Convert the caller's tap point to screen pixels, or null when
/// they did not name a field.
/// The named element's box in screen pixels, or null when the
/// caller named no element.
internal fun SmixHttpServer.focusRectPx(r: RunnerWire.NormRect?): IntArray? =
    r?.let {
        val (w, h) = displaySize()
        val l = RunnerWire.normToPixel(it.nx, w)
        val t = RunnerWire.normToPixel(it.ny, h)
        intArrayOf(
            l,
            t,
            l + RunnerWire.normToPixel(it.nw, w),
            t + RunnerWire.normToPixel(it.nh, h),
        )
    }

internal fun SmixHttpServer.awaitEditableFocus(
    budgetMs: Long,
    focusPx: IntArray? = null,
    tapped: FocusInTarget.Tapped? = null,
): FocusInTarget.Waited<AccessibilityNodeInfo> =
    FocusInTarget.waitFocus(budgetMs, { focusedTextNode(focusPx, tapped) })

/// Whatever holds focus and can be typed into, asked two ways.
///
/// `findFocus(FOCUS_INPUT)` is the framework's answer and it is the
/// right question to ask first. It is not the only place the answer
/// lives: Compose keeps focus in its own semantics layer, and on a
/// freshly composed screen it comes back empty about a field the
/// tree reports as focused in the same instant — with the IME
/// window already up. Measured on emulator-5554, twice, on the
/// first fill after the activity starts. That "first fill on a
/// screen" is exactly the shape a consumer reported.
///
/// So when the direct query has nothing, walk for it. The walk is
/// what the tree route already does, and it costs a traversal only
/// on the path where the cheap answer failed.
///
/// With `tapped`, the focused field must be the element named, inside
/// it or drawn inside it; the box is asked only when no node on screen
/// carries what was tapped.
private fun SmixHttpServer.focusedTextNode(
    focusPx: IntArray?,
    tapped: FocusInTarget.Tapped?,
): FocusInTarget.Look<AccessibilityNodeInfo> {
    val focused = anyFocusedTextNode() ?: return FocusInTarget.Look(null, null, null)
    if (tapped == null) return boxed(focused, focusPx, null)
    val chain = chainOf(focused, tapped)
    return when (val seen = FocusInTarget.decide(chain, { carriersOf(tapped) }, tapped)) {
        FocusInTarget.Seen.In -> FocusInTarget.Look(focused, "in", null)
        is FocusInTarget.Seen.Elsewhere -> {
            focused.recycle()
            FocusInTarget.Look(null, null, FocusInTarget.elsewhereOf(chain.first(), seen.tappedTakesText))
        }
        FocusInTarget.Seen.TappedNotSeen -> boxed(focused, focusPx, seen)
    }
}

/// The box rule: the focused field is kept when it overlaps the box, or
/// when nothing that takes text lies under the box — the ordinary case of
/// naming a container: a consumer's fields carry only a
/// contentDescription on the wrapping layout, so the point is the
/// layout's centre and the field that takes focus sits somewhere inside
/// it. Refusing there broke every fill in that app. Another field under
/// the box means the tap has not landed yet.
private fun SmixHttpServer.boxed(
    focused: AccessibilityNodeInfo,
    focusPx: IntArray?,
    seen: FocusInTarget.Seen?,
): FocusInTarget.Look<AccessibilityNodeInfo> {
    val (keep, box) = FocusInTarget.boxRule(
        focusPx != null,
        focusPx != null && holdsFocusPoint(focused, focusPx),
    ) { editableUnder(focusPx!!)?.also { it.recycle() } != null }
    if (!keep) {
        focused.recycle()
        return FocusInTarget.Look(null, null, null)
    }
    return FocusInTarget.Look(focused, FocusInTarget.judgedWord(seen, box), null)
}

private fun AccessibilityNodeInfo.asNode(): FocusInTarget.Node {
    val r = Rect()
    getBoundsInScreen(r)
    return FocusInTarget.nodeOf(
        viewIdResourceName, contentDescription, text, className,
        r.left, r.top, r.right, r.bottom, isEditable || canTakeText(),
    )
}

/// The focused node and its ancestors, up to the first that carries
/// what was tapped (or to the root when none does).
private fun chainOf(focused: AccessibilityNodeInfo, t: FocusInTarget.Tapped): List<FocusInTarget.Node> {
    val carries: (FocusInTarget.Node) -> Boolean = { n ->
        FocusInTarget.byIdentifier(n, t) || (t.identifier == null && FocusInTarget.byLabelOrWords(n, t))
    }
    val chain = mutableListOf(focused.asNode())
    var at: AccessibilityNodeInfo? = if (carries(chain[0])) null else focused.parent
    while (at != null) {
        at.refresh()
        val n = at.asNode()
        chain += n
        val up = if (carries(n)) null else at.parent
        at.recycle()
        at = up
    }
    return chain
}

/// One walk of every window for the nodes that carry what was tapped.
private fun SmixHttpServer.carriersOf(t: FocusInTarget.Tapped): FocusInTarget.Carriers {
    val byId = mutableListOf<FocusInTarget.Node>()
    val byWords = mutableListOf<FocusInTarget.Node>()
    fun walk(node: AccessibilityNodeInfo) {
        node.refresh()
        val n = node.asNode()
        if (FocusInTarget.byIdentifier(n, t)) byId += n
        if (FocusInTarget.byLabelOrWords(n, t)) byWords += n
        for (i in 0 until node.childCount) {
            val child = node.getChild(i) ?: continue
            walk(child)
            child.recycle()
        }
    }
    for (window in instrumentation.automation.windows) {
        val root = window.root ?: continue
        walk(root)
        root.recycle()
    }
    return FocusInTarget.Carriers(byId, byWords)
}

/// Whatever holds focus and can be typed into, without asking where.
private fun SmixHttpServer.anyFocusedTextNode(): AccessibilityNodeInfo? {
    val direct = instrumentation.automation.findFocus(
        AccessibilityNodeInfo.FOCUS_INPUT,
    )
    if (direct != null) {
        direct.refresh()
        // The framework's answer is taken only when the node agrees
        // with it. On Compose, after Enter in one field and a tap on
        // the next, `findFocus` kept returning the first field for
        // seconds — a node that, refreshed, reports `isFocused=false`
        // — while the tree showed the second one focused (measured
        // 2026-09-25, four refusals in five runs of a consumer's
        // sign-in sequence). The walk below asks every node itself.
        if (direct.isFocused && (direct.isEditable || direct.canTakeText())) return direct
        direct.recycle()
    }
    for (window in instrumentation.automation.windows) {
        val root = window.root ?: continue
        searchFocusedTextNode(root, null)?.let { return it }
    }
    return null
}

/// A typeable node whose own bounds hold this point, focused or not.
///
/// The point only decides anything when there is one: if the caller
/// aimed at a field and a *different* field has focus, the tap has
/// not landed yet and typing now would go to the wrong place. If
/// they aimed at something that is not itself typeable, the point
/// has nothing to say and whatever took focus is the answer.
private fun SmixHttpServer.editableUnder(focusPx: IntArray): AccessibilityNodeInfo? {
    for (window in instrumentation.automation.windows) {
        val root = window.root ?: continue
        searchEditableUnder(root, focusPx)?.let { return it }
    }
    return null
}

private fun SmixHttpServer.searchEditableUnder(
    node: AccessibilityNodeInfo,
    focusPx: IntArray,
): AccessibilityNodeInfo? {
    node.refresh()
    if ((node.isEditable || node.canTakeText()) && holdsFocusPoint(node, focusPx)) {
        return node
    }
    for (i in 0 until node.childCount) {
        val child = node.getChild(i) ?: continue
        val hit = searchEditableUnder(child, focusPx)
        if (hit != null) return hit
        child.recycle()
    }
    return null
}

/// Is this the field the caller named?
///
/// Focus in Compose does not move synchronously with the tap that
/// moves it, so "some editable node has focus" is true before the
/// tap as well as after — and a fill naming one field was measured
/// clearing and typing into another. With a tap point the answer is
/// no until focus reaches the field containing it; without one,
/// every focused field qualifies, which is what a fill with no
/// selector means.
private fun SmixHttpServer.holdsFocusPoint(
    node: AccessibilityNodeInfo,
    focusPx: IntArray?,
): Boolean {
    if (focusPx == null) return true
    val r = android.graphics.Rect()
    node.getBoundsInScreen(r)
    return RunnerWire.focusAccepts(r.left, r.top, r.right, r.bottom, focusPx)
}

/// Depth-first for a focused node that accepts text.
private fun SmixHttpServer.searchFocusedTextNode(
    node: AccessibilityNodeInfo,
    focusPx: IntArray?,
): AccessibilityNodeInfo? {
    node.refresh()
    if (node.isFocused && (node.isEditable || node.canTakeText()) &&
        holdsFocusPoint(node, focusPx)
    ) {
        return node
    }
    for (i in 0 until node.childCount) {
        val child = node.getChild(i) ?: continue
        val hit = searchFocusedTextNode(child, focusPx)
        if (hit != null) return hit
        child.recycle()
    }
    return null
}

/// Does this node accept text, whatever it says about being editable?
///
/// `isEditable` is a claim a toolkit has to make about itself, and
/// a Compose text field does not always make it. What is not
/// optional is the action: a node that will take `ACTION_SET_TEXT`
/// is a node characters can be put into, and that is the thing
/// being asked about.
private fun AccessibilityNodeInfo.canTakeText(): Boolean =
    actionList.any { it.id == AccessibilityNodeInfo.ACTION_SET_TEXT }
