package dev.smix.runner

import android.graphics.Rect
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo

/// The focused editable node, waited for rather than sampled.
///
/// The last look has no node when none appears in time, and says where
/// the focus was when a field outside what was tapped held it. The caller
/// recycles.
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
    accepted: FocusInTarget.Next.GoOn<AccessibilityNodeInfo>? = null,
    fieldNote: Long? = null,
): FocusInTarget.Waited<AccessibilityNodeInfo> {
    val (w, h) = displaySize()
    val held = fieldNotes.of(fieldNote)
    val req = FocusLook.Request(tapped, FocusInTarget.placeOf(tapped?.point, w, h, focusPx), focusPx, accepted, lookNoteOf(held))
    val memory = FocusLook.Memory<AccessibilityNodeInfo>()
    return FocusInTarget.waitFocus(budgetMs, { leftMs -> focusedTextNode(focusPx, req, memory, held, leftMs) })
}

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
/// carries what was tapped, and the place of the tap decides when more
/// than one goes by the name. See [FocusLook] for the looks that need no
/// walk, and [WalkScope] for the windows a walk takes.
private fun SmixHttpServer.focusedTextNode(
    focusPx: IntArray?,
    req: FocusLook.Request<AccessibilityNodeInfo>,
    memory: FocusLook.Memory<AccessibilityNodeInfo>,
    held: FieldNotes.Held?,
    leftMs: Long,
): FocusInTarget.Look<AccessibilityNodeInfo> {
    val began = android.os.SystemClock.elapsedRealtime()
    var walkMs: Long? = null
    var walked: FocusInTarget.Carriers? = null
    val focused = anyFocusedTextNode()
    val reads = FocusLook.Reads<AccessibilityNodeInfo>(
        node = { it.asNode() },
        chain = ::chainOf,
        carriers = {
            val from = android.os.SystemClock.elapsedRealtime()
            carriersOf(it, focused?.windowId ?: -1, req.place).also { c ->
                walkMs = android.os.SystemClock.elapsedRealtime() - from
                walked = c
            }
        },
        box = { boxOf(it, focusPx) },
        noted = { stillNoted(held, it) },
    )
    val looked = FocusLook.look(focused, leftMs, req, memory, reads)
    val look = looked.look
    val ms = android.os.SystemClock.elapsedRealtime() - began
    android.util.Log.i(RouteLog.TAG, FocusLook.line(ms, walkMs, walked, look, looked.why))
    return look
}

private fun SmixHttpServer.boxOf(focused: AccessibilityNodeInfo, focusPx: IntArray?): FocusInTarget.Box =
    FocusInTarget.boxRule(
        focusPx != null,
        focusPx != null && holdsFocusPoint(focused, focusPx),
    ) { editableUnder(focusPx!!)?.also { it.recycle() } != null }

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

/// One walk for the nodes that carry what was tapped, and how many fields
/// go by it: first the windows [WalkScope] scopes to the place, then, when
/// that leaves the answer open, every window left.
///
/// On API 34 and above the cache is emptied once before the first root and
/// every node is fetched fresh, as `/tree` reads them; before that each node
/// is refreshed.
private fun SmixHttpServer.carriersOf(t: FocusInTarget.Tapped, focusedWindow: Int, place: FocusInTarget.Place?): FocusInTarget.Carriers {
    val tally = FocusTally(t)
    val fresh = clearedForWalk(instrumentation.automation)
    fun walk(node: AccessibilityNodeInfo?) {
        if (node == null) return tally.missed()
        if (!fresh) node.refresh()
        tally.enter(node.asNode())
        for (i in 0 until node.childCount) walk(node.getChild(i))
        tally.leave()
        node.recycle()
    }
    val windows = instrumentation.automation.windows
    if (windows.isEmpty()) tally.missed()
    val byId = windows.associateBy { it.id }
    val all = windows.map { WalkScope.Window(it.id, it.type == AccessibilityWindowInfo.TYPE_APPLICATION, HitReader.touchRects(it)) }
    val scoped = WalkScope.windowsToWalk(all, focusedWindow, place)
    for (window in scoped) walk(byId.getValue(window.id).root)
    if (WalkScope.widens(tally.carriers(), t)) {
        for (window in WalkScope.rest(all, scoped)) walk(byId.getValue(window.id).root)
    }
    return tally.carriers()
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
/// nothing typeable lies under the point, the focus is refused, as
/// for another field.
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
internal fun AccessibilityNodeInfo.canTakeText(): Boolean =
    actionList.any { it.id == AccessibilityNodeInfo.ACTION_SET_TEXT }
