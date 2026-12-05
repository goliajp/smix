package dev.smix.runner

import org.json.JSONObject
import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

/// What a touch at `(px, py)` is about to be delivered to, read from
/// the tree the caller aimed from; see [HitReader].
internal fun SmixHttpServer.hitChainAt(session: IHTTPSession, reader: HitChain.Reader, px: Int, py: Int): HitChain.Reading {
    val app = if (reader == HitChain.Reader.SEMANTICS) probeTarget(session) else null
    val (w, h) = displaySize()
    return HitReader(instrumentation).read(reader, app, HitChain.Box(0, 0, w, h), px, py)
}

/// The display's size, in the pixels a touch is injected in.
///
/// The one place it is read. The tree's root, the probe tree's
/// `screen`, and every normalised coordinate a caller sends are all
/// this number: the host divides a node's centre by the root and this
/// runner multiplies the share back by the display, so any second
/// source for either end moves every selector tap by the ratio
/// between them. It had two — the root was the union of readable
/// windows, and the probe's `screen` was measured in the app's
/// process — and a dialog's confirm button was pressed 800 pixels
/// below the dialog.
internal fun SmixHttpServer.displaySize(): Pair<Int, Int> = device.displayWidth to device.displayHeight

/// The display's size (from [displaySize], the one place it is read)
/// and its density — how many of the pixels every reader here reports
/// make one device-independent point. The density is the display's
/// own, override included, which is what the app is laid out in.
internal fun SmixHttpServer.serveDisplay(): Response {
    val (w, h) = displaySize()
    val density = instrumentation.targetContext.resources.displayMetrics.density
    val body = RunnerWire.displayBody(w, h, density)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

/// What an app on the device reads of its accessibility settings, for
/// what the runner's process reads the same way an app does: touch
/// exploration, which TalkBack turns on. Not `isEnabled` — the runner's
/// own connection makes that true whatever is on — and not whether
/// animators run: a process reads the animator scale when it first makes
/// a window, and the runner makes none.
internal fun SmixHttpServer.serveAccessibility(): Response {
    val ctx = instrumentation.targetContext
    val am = ctx.getSystemService(android.view.accessibility.AccessibilityManager::class.java)
    val body = org.json.JSONObject()
        .put("platform", "android")
        .put("touchExploration", am.isTouchExplorationEnabled)
        .toString()
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}
