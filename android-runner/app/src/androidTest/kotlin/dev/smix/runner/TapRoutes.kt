package dev.smix.runner

import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import fi.iki.elonen.NanoHTTPD
import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

internal fun SmixHttpServer.serveTapAtNormCoord(session: IHTTPSession): Response {
    // OK MEANS: injected — the finger went down and came up, each as one
    // touchscreen event the system took. Whether the app did anything is
    // the next assertion.
    val clock = stageTimer()
    val payload = readBodyString(session)
    val req = RunnerWire.decodeNormCoord(payload)
    val (w, h) = displaySize()
    val px = RunnerWire.normToPixel(req.nx, w)
    val py = RunnerWire.normToPixel(req.ny, h)
    val noteAsked = when (val d = TypedRequest.decoded(payload, FieldNote::askedOf)) {
        is TypedRequest.Decoded.Ok -> d.req
        is TypedRequest.Decoded.BadRequest -> return newFixedLengthResponse(Response.Status.BAD_REQUEST, "application/json", d.body)
    }
    val noteRoot = when (val d = TypedRequest.decoded(payload, FieldNote::rootOf)) {
        is TypedRequest.Decoded.Ok -> d.req
        is TypedRequest.Decoded.BadRequest -> return newFixedLengthResponse(Response.Status.BAD_REQUEST, "application/json", d.body)
    }
    // one device-independent point, the host's slack between two readings
    val slack = maxOf(1, kotlin.math.round(instrumentation.targetContext.resources.displayMetrics.density).toInt())
    // Before the touch: a confirm that lands takes its dialog away; a covered target is touched where it shows.
    val placed = clock.timed("aim") {
        AimCheck.place(AimCheck.decode(payload), px, py, w, h, slack) { x, y -> hitChainAt(session, RunnerWire.decodeAimedBy(payload), x, y) }
    }
    if (placed is AimCheck.Placement.Refuse) return newFixedLengthResponse(Response.Status.CONFLICT, "application/json", placed.body)
    val (tx, ty, chain) = (placed as AimCheck.Placement.Touch).let { Triple(it.x, it.y, it.reading) }
    // a fill's tap: what is under the point it touches, before the touch moves anything
    val fieldNote = noteAsked?.let { box ->
        clock.timed("note") {
            val noted = noteFieldAt(tx, ty, FieldNote.Asked(focusRectPx(box)!!, focusRectPx(noteRoot)), slack)
            val kept = (noted as? FieldNote.Noted.Kept)?.field?.ref
            fieldNotes.keep(kept?.let { FieldNotes.Held(it, seenOf(it)) }).also {
                android.util.Log.i(RouteLog.TAG, FieldNote.line(it, noted))
            }
        }
    }
    val ok = clock.timed("touch") {
        TapBurst.decode(payload).touch(
            { input.press(tx, ty) }, { input.hold(tx, ty, it) }, Thread::sleep,
        )
    }
    // No idle wait after the touch. `waitForIdle(500)` waited for half a
    // second without accessibility events, which a tap that changes
    // anything always produces: ~490 ms on four taps in five. With the
    // fixture's main thread busy every frame, a tree read right after
    // the tap saw the tap's effect ten times in ten with and without
    // it, and the host already waits where it reads — a step's
    // implicit wait, and a target holding still across two readings
    // before the next touch.
    val body = RunnerWire.tapAtNormCoordBody(ok, w, h, tx, ty, chain, fieldNote)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

internal fun SmixHttpServer.serveTapById(session: IHTTPSession): Response {
    // OK MEANS: action-performed — an accessibility ACTION_CLICK
    // reported that it ran, or, on the touch fallback, a node
    // matching the id was found and clicked. `UiObject2.click()`
    // returns nothing, so on that path `ok` says a gesture was made
    // on a node that existed, and `path` says which of the two it
    // was. Neither is a claim about the app having reacted.
    //
    // NanoHTTPD lowercases header names.
    val targetPackage = session.headers["app-bundle-id"]
    val answer = TapById.answerTapById(
        readBodyString(session),
        targetPackage,
        clock = { routeClock(it) },
        node = { clickableByViewId(it, targetPackage) },
        // `path:"touch"` means no look within the bound found a node whose
        // ACTION_CLICK ran: it has none, or it is not in the a11y tree.
        touchTarget = { id -> device.findObject(By.res(RunnerWire.viewIdPattern(id)))?.let { obj -> { obj.click() } } },
    )
    val response = newFixedLengthResponse(Response.Status.lookup(answer.status), "application/json", answer.body)
    answer.match?.let { response.addHeader("X-View-Id-Match", it) }
    return response
}

/// One look for the node, with its click.
///
/// Prefer AccessibilityNodeInfo.performAction(ACTION_CLICK) over
/// UiObject2.click() because Compose Button onClick fires reliably
/// through the a11y action path even when a sibling AndroidView (MapView
/// / PlayerView / PreviewView) GestureDetector would intercept a
/// synthesized touch event. Views without ACTION_CLICK in their actions
/// list are left to the touch.
///
/// Looked at again until the bound, for the node AND its ACTION_CLICK:
/// Compose recompose vs. a11y semantics commit is asynchronous (NavHost
/// transitions especially), and a single look loses the race
/// intermittently.
private fun SmixHttpServer.clickableByViewId(id: String, targetPackage: String?): TapById.Node? {
    val (node, matched) = findNodeByViewId(id, targetPackage)
    if (node == null) return null
    if (node.actionList.none { it.id == AccessibilityNodeInfo.ACTION_CLICK }) {
        node.recycle()
        return TapById.Node(matched, null)
    }
    return TapById.Node(matched) {
        node.performAction(AccessibilityNodeInfo.ACTION_CLICK).also { node.recycle() }
    }
}

/// Find first node matching `viewIdResourceName`, returning it
/// alongside the spelling that hit (null when the manual walk
/// answered instead). Candidates come from
/// `RunnerWire.viewIdCandidates`: the bare id, the app under test
/// qualified by the App-Bundle-Id header, then the runner's own
/// test package. This comment used to name `com.example.app` among
/// them — that placeholder was removed from the candidate list, and
/// saying otherwise here outlived the code by a day.
/// Caller owns the returned node and MUST
/// recycle.
///
/// Manual AccessibilityNodeInfo recycling during tree traversal
/// poisons the framework cache and causes subsequent /tree queries
/// to return stale state, breaking yaml flows where an optional
/// tap (find-fail) precedes a real tap. Strict
/// findAccessibilityNodeInfosByViewId handles recycling internally
/// — let the framework own that lifecycle.
///
/// We walk `uiAutomation.windows` (multi-window) instead of
/// `rootInActiveWindow` (single-window). Mirrors `/tree` builder and
/// UiObject2 lookup, which both walk all windows. Compose app
/// content isn't always the focused window (e.g. when a SystemUI
/// IME / overlay grabs focus); single-window lookup silently misses
/// the app content and forces touch-fallback for every tap. Multi-
/// window matches what the caller sees in /tree, which is the
/// consistent surface they expect to address by id.
private fun SmixHttpServer.findNodeByViewId(
    shortId: String,
    targetPackage: String?,
): Pair<AccessibilityNodeInfo?, String?> {
    val candidates = RunnerWire.viewIdCandidates(shortId, targetPackage)
    for (window in instrumentation.automation.windows) {
        val root = window.root ?: continue
        for (cand in candidates) {
            val hits = root.findAccessibilityNodeInfosByViewId(cand)
            if (hits.isNotEmpty()) {
                val node = hits[0]
                hits.drop(1).forEach { it.recycle() }
                // The spelling travels with the node. Without it the
                // caller cannot tell a strict hit from the walk
                // below, and those two returning the same node is
                // exactly how a placeholder package survived here.
                return node to cand
            }
        }
    }
    // Manual walk fallback. Reality observed: Compose
    // `testTagsAsResourceId = true` emits viewIdResourceName on
    // every Composable Button and /tree dumps surface the ids
    // correctly, but `findAccessibilityNodeInfosByViewId` returns
    // empty for them (likely because Compose synthesizes virtual
    // resource ids that aren't registered with the framework's
    // resource lookup table — a structural Compose ↔
    // AccessibilityFramework gap; not fixable by FLAG_REPORT_VIEW_IDS
    // or window iteration alone).
    //
    // The walk doesn't recycle traversed children (manual recycle
    // during tree traversal evicts framework cache entries that
    // subsequent ops need, breaking optional-tap patterns). Memory
    // cost per query is small — one walk per look — and the
    // leak only matters under sustained pressure. Accept it for
    // chained NavHost reliability.
    //
    // Flush pending accessibility events before re-reading windows.
    // UiAutomator2 caches windows[].root snapshots; after a NavHost
    // transition the visual UI advances (screenshots confirm the
    // next screen is rendered) but `automation.windows[].root` still
    // reports the previous screen unless we wait for the
    // accessibility event stream to settle. `waitForIdle(idleTime,
    // globalTimeout)` blocks until no accessibility events arrived
    // for `idleTime` ms, and throws once `globalTimeout` elapses: a
    // screen that keeps moving is walked as it is. 500ms idle /
    // 2000ms cap is generous for Compose recompose + NavHost
    // transition without leaking into pathological slow runs.
    TapById.idleOrNot { instrumentation.automation.waitForIdle(500, TapById.LOOK_IDLE_MS) }
    for (window in instrumentation.automation.windows) {
        val root = window.root ?: continue
        root.refresh()
        val found = walkFindByViewIdNoRecycle(root, shortId)
        if (found != null) return found to null
    }
    return null to null
}

/// Recursive walk matching `viewIdResourceName` short suffix
/// (post-`:id/` strip). Does NOT recycle child nodes — see the
/// findNodeByViewId comment for the cache-poisoning constraint that
/// forces this. Returns a fresh `obtain()` copy on match so the
/// caller's `.recycle()` is independent of the framework's window-
/// owned tree.
private fun SmixHttpServer.walkFindByViewIdNoRecycle(
    node: AccessibilityNodeInfo,
    shortId: String,
): AccessibilityNodeInfo? {
    // Per-node refresh re-syncs each AccessibilityNodeInfo with
    // current framework state. Coarse root.refresh() (caller side)
    // only refreshes the top node; cached descendants keep stale
    // state for chained NavHost transitions. Refreshing each
    // descendant before reading viewIdResourceName forces the
    // framework to honor any pending semantics updates from the most
    // recent Compose recompose.
    node.refresh()
    val vid = node.viewIdResourceName
    if (vid != null && vid.isNotEmpty()) {
        val short = vid.substringAfter(":id/", vid)
        if (short == shortId) {
            return AccessibilityNodeInfo.obtain(node)
        }
    }
    for (i in 0 until node.childCount) {
        val child = node.getChild(i) ?: continue
        val found = walkFindByViewIdNoRecycle(child, shortId)
        if (found != null) return found
        // Intentional: no `child.recycle()` — see comment above.
    }
    return null
}

internal fun SmixHttpServer.serveDoubleTapAtNormCoord(session: IHTTPSession): Response {
    // OK MEANS: injected — both taps went in. One of two landing is
    // not a double tap, so the answer is the conjunction.
    val payload = readBodyString(session)
    val req = RunnerWire.decodeNormCoord(payload)
    val (w, h) = displaySize()
    val px = RunnerWire.normToPixel(req.nx, w)
    val py = RunnerWire.normToPixel(req.ny, h)
    val chain = hitChainAt(session, RunnerWire.decodeAimedBy(payload), px, py)
    val first = input.press(px, py)
    // Standard double-tap inter-tap window — 150ms is below most
    // systems' DOUBLE_TAP_TIMEOUT (300ms) so events register as a
    // pair, not as two separate taps.
    Thread.sleep(150)
    val second = input.press(px, py)
    val body = RunnerWire.doubleTapBody(first && second, px, py, chain)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

internal fun SmixHttpServer.serveLongPressAtNormCoord(session: IHTTPSession): Response {
    // OK MEANS: injected — the finger went down, stayed for the
    // duration, and came up, each as one touchscreen event.
    //
    // Not `UiDevice.swipe(x, y, x, y, steps)`: that holds by sending
    // a move every 5 ms and waits for the app to finish each one, so a
    // 1.5 s press was 300 moves and took 10 s on an idle screen, and
    // an app slow to finish them failed it outright. A long press is
    // the time between down and up; nothing in between is needed.
    val payload = readBodyString(session)
    val req = RunnerWire.decodeLongPressAtNormCoord(payload)
    val (w, h) = displaySize()
    val px = RunnerWire.normToPixel(req.nx, w)
    val py = RunnerWire.normToPixel(req.ny, h)
    val chain = hitChainAt(session, RunnerWire.decodeAimedBy(payload), px, py)
    val injected = input.hold(px, py, req.durationMs)
    val body = RunnerWire.longPressBody(injected, px, py, req.durationMs, chain)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}
