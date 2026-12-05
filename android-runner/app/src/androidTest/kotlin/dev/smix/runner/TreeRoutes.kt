package dev.smix.runner

import android.app.UiAutomation
import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.platform.app.InstrumentationRegistry
import fi.iki.elonen.NanoHTTPD
import org.json.JSONArray
import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

/**
 * What the in-process probe says, or that there is not one.
 *
 * The probe lives in the app under test, not here — it can read the
 * semantics tree because it is in that process, and this runner cannot.
 * So this asks across a content provider and reports the answer
 * verbatim, including its absence.
 *
 * Absence is an answer, not an error: most apps will not carry the
 * probe and everything works without it. What must never happen is the
 * two being confused. "The screen is busy" and "nobody told me
 * anything" want different waits, and one value for both is how 250 ms
 * of guessing became indistinguishable from being told.
 *
 * The app is named by the caller when the caller has a name to give.
 * A flow always does. The CLI does not, and for as long as that meant
 * "no probe", `smix tree` answered from the accessibility projection
 * while a flow on the same screen answered from the semantics tree.
 * So when nobody said, the window holding the focus says — see
 * [ProbeTarget], which is the only place that inference is made.
 */
internal fun SmixHttpServer.serveProbe(session: NanoHTTPD.IHTTPSession): Response {
    val app = probeTarget(session).orEmpty()
    if (app.isEmpty()) {
        return newFixedLengthResponse(
            Response.Status.OK, "application/json",
            """{"present":false,"why":"no app was named and no application window holds the focus; ask /probe?app=<applicationId>"}""",
        )
    }
    val body = ProbeCall.presence(InstrumentationRegistry.getInstrumentation().context, app)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

/** The probe's semantics tree with the screen's size, or why there is none. */
internal fun SmixHttpServer.serveProbeTree(session: NanoHTTPD.IHTTPSession): Response {
    val app = probeTarget(session)
    val ctx = InstrumentationRegistry.getInstrumentation().context
    val (status, roots) = ProbeTreeAnswer.answer(app) {
        ProbeCall.call(ctx, app.orEmpty(), "tree")?.getString("tree")
    }
    if (status != 200) {
        val refused = Response.Status.lookup(status) ?: Response.Status.INTERNAL_ERROR
        return newFixedLengthResponse(refused, "application/json", roots)
    }
    // The screen's size travels with the tree because the consumer
    // normalises against the root's rectangle, and the probe's roots
    // cover only what Compose occupies. It is this runner's screen: a
    // tap is turned back into pixels here, so one number serves both
    // ends. Roles are named on the way past, with the table the
    // accessibility path uses.
    val (w, h) = displaySize()
    val tree = ProbeRoles.fill("""{"screen":[$w,$h],"roots":$roots}""")
    // asked for by `smix tree` only: it costs a second walk of the windows
    val body = if (session.parameters["touch"]?.firstOrNull() != "1") tree
    else ProbeTouch.fill(tree, TouchDelegates.areas(instrumentation.automation))
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

internal fun SmixHttpServer.serveTree(session: IHTTPSession): Response {
    // Walk UiAutomation.windows directly instead of
    // device.dumpWindowHierarchy. The XML dump only emits one window
    // hierarchy at a time and on some Android versions skips the
    // foreground app window (returning only status_bar — observed on
    // API 33 emulator with android-runner test instrumentation in
    // separate process from the app). Direct AccessibilityNodeInfo
    // walk via UiAutomation iterates all attached windows and
    // surfaces Compose testTag via
    // AccessibilityNodeInfo.viewIdResourceName.
    //
    // Snapshot-freshness headers, parity with the iOS runner:
    // `X-Tree-Snapshot-Refresh-Count` is a monotonic count of
    // successful /tree serves since runner boot,
    // `X-Tree-Snapshot-Wall-Ms` is this walk's end-to-end wall.
    // The pair lets callers detect snapshot pipeline stalls /
    // slowdown across a batch without any wire-body change.
    val walkStart = System.currentTimeMillis()
    val automation = instrumentation.automation
    val asked = session.parameters["hollow"]?.firstOrNull()?.takeIf { it.isNotEmpty() }
    // `@probe`: the app the probe routes would ask, hollow only when it
    // carries a probe, and the header says which — the host's
    // `/probe` question answered in the same request
    val probe = if (asked == HOLLOW_IF_PROBE) {
        ProbeCall.hello(InstrumentationRegistry.getInstrumentation().context, probeTarget(session))
    } else {
        null
    }
    val hollow = if (asked == HOLLOW_IF_PROBE) probe?.first else asked
    val ids = hollow?.let(::appWindowIds).orEmpty()
    val askedMs = System.currentTimeMillis() - walkStart
    val root = TreeBuilder.fromWindows(automation, displaySize(), hollow, ids)
    val wallMs = System.currentTimeMillis() - walkStart
    val refreshCount = treeServeCounter.incrementAndGet()
    val resp = newFixedLengthResponse(
        Response.Status.OK,
        "application/json",
        root.toString(),
    )
    resp.addHeader("X-Tree-Snapshot-Refresh-Count", refreshCount.toString())
    resp.addHeader("X-Tree-Snapshot-Wall-Ms", wallMs.toString())
    // the part of the wall spent asking the app's probe which windows are its own
    resp.addHeader("X-Tree-App-Windows-Ms", askedMs.toString())
    if (asked == HOLLOW_IF_PROBE) {
        resp.addHeader(PROBE_HEADER, probe?.let { (app, library) -> "present $app $library" } ?: "absent")
    }
    return resp
}

/// Every attached window, and whether its root could be read.
///
/// `/tree` answers "what is on screen"; this answers "why is
/// something not". A consumer reported the tree carrying only the
/// SystemUI windows and not their app's, and neither of us could
/// tell from here whether their app's window was absent from the
/// list or present and unreadable — different problems, identical
/// symptom, and no way to look.
/// The ids of `app`'s windows, from its probe; empty when there is no
/// probe or it is older than the question, and its windows are then
/// read the ordinary way.
private fun SmixHttpServer.appWindowIds(app: String): Set<Int> = try {
    ProbeCall.call(InstrumentationRegistry.getInstrumentation().context, app, "windows")
        ?.getIntArray("windowIds")?.toSet().orEmpty()
} catch (_: Exception) {
    emptySet()
}

internal fun SmixHttpServer.serveWindows(): Response {
    val rows = JSONArray()
    val windows = instrumentation.automation.windows
    for ((i, w) in windows.withIndex()) {
        val root = w.root
        rows.put(
            TreeWire.windowRowJson(
                index = i,
                type = w.type,
                layer = w.layer,
                active = w.isActive,
                focused = w.isFocused,
                rootReadable = root != null,
                packageName = root?.packageName?.toString(),
                kind = WindowRules.kindOf(w.type),
            ),
        )
        root?.recycle()
    }
    val body = TreeWire.windowsJson(rows).toString()
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}
