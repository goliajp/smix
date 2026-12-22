package dev.smix.runner

import androidx.test.uiautomator.UiDevice
import fi.iki.elonen.NanoHTTPD

class SmixHttpServer(
    port: Int,
    internal val device: UiDevice,
    internal val instrumentation: android.app.Instrumentation,
) : NanoHTTPD(port) {
    // How many deletes the fallback clear sends to a focused field that
    // refuses the set. A bound, not a guarantee: a longer field
    // survives it, which is why `/clear-text` reports which path ran.
    internal val FALLBACK_DELETE_COUNT = 64

    internal val input = Input(instrumentation)

    /// When this server began serving, for `/health`.
    internal var startedAtMs = 0L
        private set

    override fun start(timeout: Int, daemon: Boolean) {
        // before the socket is bound: a request can arrive before start returns
        startedAtMs = System.currentTimeMillis()
        super.start(timeout, daemon)
    }

    internal val HOLLOW_IF_PROBE = "@probe"
    internal val PROBE_HEADER = "X-Smix-Probe"

    /// Delete keys per shell command in the fallback, so the route can stop
    /// between commands when its limit runs out.
    internal val DELETE_BATCH = 16

    // /tree serve counter for the X-Tree-Snapshot-Refresh-Count
    // header (parity with the iOS runner).
    internal val treeServeCounter = java.util.concurrent.atomic.AtomicLong(0)

    // Rate-limit screenshots (parity with the iOS pacer). A tight OCR
    // loop otherwise contends with UiAutomator; the floor is cheap
    // insurance. Elapsed-realtime clock so it is monotonic across the
    // process. See ScreenshotPacer.
    internal val screenshotPacer = ScreenshotPacer(nowMs = { android.os.SystemClock.elapsedRealtime() })

    /// How long `input-text` waits for a field to take focus.
    ///
    /// The tap that focuses it lands immediately before, and on a cold
    /// screen the IME needs a moment.
    ///
    /// This said "two seconds is well past what that takes on
    /// emulator-5554" and that had stopped being true. Measured
    /// 2026-08-31 on a freshly booted emulator-5554: tap the Settings
    /// search bar, and `mInputShown` flips at t=2s -- exactly the budget,
    /// so whether a caller got a focused field was a coin toss. What came
    /// out was `no_focused_field`, a sentence about this contract, from a
    /// release gate that is about whether a flag changed the driver's
    /// path.
    ///
    /// Six seconds instead: three times the slowest arrival measured
    /// here, and still short enough that a genuinely unfocused field
    /// fails while the caller is watching rather than at some timeout
    /// nobody will sit through. A budget set to the measurement is a
    /// budget that fails half the time.
    internal val FOCUS_SETTLE_MS = RouteLimits.FOCUS_SETTLE_MS

    /// How long to keep watching for the characters to appear.
    ///
    /// The field publishes to its accessibility node asynchronously, so
    /// this is a deadline on an event that has usually already
    /// happened, not a settle everyone pays. A fill that lands returns
    /// as soon as the reading matches — typically on the first look.
    internal val TEXT_LAND_MS = 2000L

    /// How long to wait for the IME window to leave after back.
    ///
    /// Sibling of `BACK_SETTLE_MS` below and deliberately not merged
    /// with it: both watch for something after a back key, but they
    /// watch different things — the keyboard's window leaving, versus
    /// the screen behind it changing. One parameterised loop would make
    /// the reader work out which question it was asking today.
    internal val KEYBOARD_GONE_MS = 2000L

    /// How long `/back` watches the screen before giving up, and how
    /// often it looks. The iOS runner's notes record that looking less
    /// often (250ms) was measured and came back worse.
    internal val BACK_SETTLE_MS = 2000L
    internal val BACK_POLL_MS = 50L

    /// How long the screen must read the same before the back key goes
    /// in, and how long `/back` waits for that. A tap's navigation can
    /// still be landing when the next step's back arrives — see
    /// `BeforeSettle`. The wait covers an activity a loaded emulator
    /// takes three seconds to make readable, and leaves the settle and
    /// both deep readings inside the route's limit.
    internal val BACK_STILL_MS = 300L
    internal val BACK_BEFORE_MS = 6000L

    /// How long to wait for the display to reach the rotation asked
    /// for.
    internal val ROTATION_ARRIVES_MS = 3000L

    /// How long the display has to read the rotation asked for, at
    /// every look, before the turn is answered as made.
    internal val ROTATION_STAYS_MS = 500L

    /// How long to wait for a resized window to read back at its new
    /// bounds.
    internal val RESIZE_ARRIVES_MS = 2000L

    /// The limit of one `am stack list` while waiting for it.
    internal val LOOK_SHELL_MS = 1000L

    /// How long to wait for the named package to own the foreground.
    internal val FOREGROUND_ARRIVES_MS = 3000L

    /// The bound on one screen-structure reading — see `structureHash`.
    ///
    /// Per window, and a constant. It was a total cap divided by how
    /// many windows were on screen, which put "how many windows are
    /// there today" inside every window's hash: one transient window
    /// appearing moved the budget, and unrelated windows then read
    /// differently while nothing about them had changed. A reading must
    /// not depend on the instrument's own state.
    ///
    /// Spending it per window rather than in window order is the part
    /// worth keeping: a single shared budget was eaten by the status
    /// and navigation bars, which sort first by id, and the app's
    /// window never got looked at.
    internal val STRUCTURE_DEPTH_CAP = 4
    internal val STRUCTURE_WINDOW_BUDGET = 40

    /// The whole-tree reading `/back` takes before the key and at its
    /// deadline — see `deepVerdict`. Bounded only so a runaway tree
    /// cannot hold the route.
    internal val DEEP_WINDOW_BUDGET = 5000

    /// How many more whole-tree readings `/back` takes, looking for two in
    /// a row that agree, before it gives up on having one to judge with.
    internal val DEEP_STEADY_TRIES = 3

    // NanoHTTPD serves each connection on its own thread, so the body
    // drained in `serve` reaches that request's handler and no other.
    private val drainedBody = ThreadLocal<String>()

    override fun serve(session: IHTTPSession): Response {
        val uri = session.uri
        // Drain the request body before routing, always.
        //
        // NanoHTTPD keeps the connection alive and does NOT consume an
        // unread body, so the leftover bytes become the front of the next
        // request line on the same socket. Four handlers took no session
        // and so never read theirs (/back, /hide-keyboard,
        // /session/close-all, /session/list) — every one of them is
        // POSTed with `{}`, and the request that followed died with
        // `HTTP verb {}GET unhandled`. Found by running a flow on an
        // emulator; no unit test can see it, because the defect is in
        // the connection's state rather than in any one message.
        //
        // Draining here rather than in each handler makes it structural:
        // a new POST route cannot forget.
        drainedBody.remove()
        if (session.method == Method.POST || session.method == Method.PUT) {
            drainedBody.set(RequestBody.read(session.inputStream, session.headers["content-length"]?.toLongOrNull()))
        }
        // Each route leaves one line in the device log — when it came in,
        // what it answered, how long it took and, for a route that keeps a
        // clock, each stage — so a route that ran long can be read back
        // after the fact.
        val arrived = android.os.SystemClock.elapsedRealtime()
        RouteLog.current.remove()
        val response = try {
            when {
                // LONGEST WAIT /health: 0 ms
                uri == "/health" && session.method == Method.GET -> serveHealth()
                // LONGEST WAIT /record/start: 0 ms
                uri == "/record/start" && session.method == Method.POST -> serveRecordStart()
                // LONGEST WAIT /record/poll: 0 ms
                uri == "/record/poll" && session.method == Method.GET -> serveRecordPoll()
                // LONGEST WAIT /record/stop: 0 ms
                uri == "/record/stop" && session.method == Method.POST -> serveRecordStop()
                // LONGEST WAIT /screenshot: 3000 ms — the screenshot pacer holds for up to its 3 s circuit
                uri == "/screenshot" && session.method == Method.GET -> serveScreenshot()
                // LONGEST WAIT /display: 0 ms
                uri == "/display" && session.method == Method.GET -> serveDisplay()
                // LONGEST WAIT /accessibility: 0 ms
                uri == "/accessibility" && session.method == Method.GET -> serveAccessibility()
                // LONGEST WAIT /tree: 0 ms
                uri == "/tree" && session.method == Method.GET -> serveTree(session)
                // LONGEST WAIT /probe: 0 ms — the app's probe answers through a ContentResolver call with no bound; the host ends it
                uri == "/probe" && session.method == Method.GET -> serveProbe(session)
                // LONGEST WAIT /probe/tree: 0 ms — as /probe
                uri == "/probe/tree" && session.method == Method.GET -> serveProbeTree(session)
                // LONGEST WAIT /tap-at-norm-coord: from the request — times × interval and each touch
                uri == "/tap-at-norm-coord" && session.method == Method.POST ->
                    serveTapAtNormCoord(session)
                // LONGEST WAIT /swipe-at-norm-coord: 500 ms — a 0.5 s idle wait
                uri == "/swipe-at-norm-coord" && session.method == Method.POST -> serveSwipeAtNormCoord(session)
                // LONGEST WAIT /scroll-screen: 500 ms — a 0.5 s idle wait
                uri == "/scroll-screen" && session.method == Method.POST -> serveScrollScreen(session)
                // LONGEST WAIT /pinch-at-norm-coord: from the request — durationMs + panMs and 0.4 s around them (PREROLL_MS, HOLD_MS), then a 0.5 s idle wait
                uri == "/pinch-at-norm-coord" && session.method == Method.POST ->
                    servePinch(session)
                // LONGEST WAIT /drag-at-norm-coord: from the request — holdMs + durationMs + releaseMs, then a 0.5 s idle wait
                uri == "/drag-at-norm-coord" && session.method == Method.POST -> serveDrag(session)
                // LONGEST WAIT /mouse-at-norm-coord: 800 ms — a drag's 16 events 16 ms apart, then a 0.5 s idle wait
                uri == "/mouse-at-norm-coord" && session.method == Method.POST ->
                    serveMouse(session)
                // LONGEST WAIT /window-size: 6000 ms — RESIZE_ARRIVES_MS and one look past it; the shell commands before it start only while the route's limit lasts
                uri == "/window-size" && session.method == Method.POST -> serveWindowSize(session)
                // LONGEST WAIT /window-bounds: 2000 ms — two shell commands, each within the route's limit
                uri == "/window-bounds" && session.method == Method.POST -> serveWindowBounds(session)
                // LONGEST WAIT /swipe-once: 500 ms — a 0.5 s idle wait
                uri == "/swipe-once" && session.method == Method.POST -> serveSwipeOnce(session)
                // LONGEST WAIT /press-key-combo: 500 ms — a 0.5 s idle wait
                uri == "/press-key-combo" && session.method == Method.POST ->
                    servePressKeyCombo(session)
                // LONGEST WAIT /press-key: 500 ms — a 0.5 s idle wait
                uri == "/press-key" && session.method == Method.POST ->
                    servePressKey(session)
                // LONGEST WAIT /back: 11500 ms — the wait for a still screen (BACK_BEFORE_MS) and the back settle (BACK_SETTLE_MS), each with one look past it
                uri == "/back" && session.method == Method.POST -> serveBack()
                // LONGEST WAIT /hide-keyboard: 6500 ms — a 0.5 s idle wait, KEYBOARD_GONE_MS and one look past it
                uri == "/hide-keyboard" && session.method == Method.POST -> serveHideKeyboard()
                // LONGEST WAIT /set-orientation: 14300 ms — a 0.8 s idle wait, ROTATION_ARRIVES_MS, two looks past it (one that first reads the rotation asked for, one that reads whether it stayed), ROTATION_STAYS_MS and a refusal's 2 s dumpsys read
                uri == "/set-orientation" && session.method == Method.POST ->
                    serveSetOrientation(session)
                // LONGEST WAIT /tap-by-id: from the request — lookBoundMs (1.5 s when it names none), then on a screen that never goes idle the 2 s idle waits of the last two looks, 75 ms between them, UiAutomator's 10 s idle wait in the touch lookup and again in its click, and one look past the bound
                uri == "/tap-by-id" && session.method == Method.POST -> serveTapById(session)
                // LONGEST WAIT /double-tap-at-norm-coord: 650 ms — 150 ms between the taps and a 0.5 s idle wait
                uri == "/double-tap-at-norm-coord" && session.method == Method.POST ->
                    serveDoubleTapAtNormCoord(session)
                // LONGEST WAIT /long-press-at-norm-coord: from the request — durationMs, then a 0.5 s idle wait
                uri == "/long-press-at-norm-coord" && session.method == Method.POST ->
                    serveLongPressAtNormCoord(session)
                // LONGEST WAIT /input-text: from the request — budgetMs
                uri == "/input-text" && session.method == Method.POST -> serveInputText(session)
                // LONGEST WAIT /clear-text: 31000 ms — FOCUS_SETTLE_MS, CLEAR_KEYS_MS, CLEAR_RUNS runs of DELETE_KEYS_MS, CLEAR_BOUND_MAX_MS, and one look past each of its two polls
                uri == "/clear-text" && session.method == Method.POST -> serveClearText(session)
                // LONGEST WAIT /windows: 0 ms
                uri == "/windows" && session.method == Method.GET -> serveWindows()
                // LONGEST WAIT /foreground: 7500 ms — a 0.5 s idle wait, FOREGROUND_ARRIVES_MS and one look past it
                uri == "/foreground" && session.method == Method.POST -> serveForeground(session)
                // LONGEST WAIT /find-text-by-ocr: 8000 ms — the screenshot pacer (3 s) and the recogniser latch (5 s)
                uri == "/find-text-by-ocr" && session.method == Method.POST ->
                    serveFindTextByOcr(session)
                // LONGEST WAIT /system-popups: 0 ms
                uri == "/system-popups" && session.method == Method.GET -> serveSystemPopups(session)
                // LONGEST WAIT /system-popup-action: 500 ms — a 0.5 s idle wait
                uri == "/system-popup-action" && session.method == Method.POST ->
                    serveSystemPopupAction(session)
                // LONGEST WAIT /webview-eval: 11000 ms — the WebView bridge's 5 s connect and 6 s read
                uri == "/webview-eval" && session.method == Method.POST ->
                    serveWebViewEvalProxy(session)
                // LONGEST WAIT /session/open: 500 ms — a 0.5 s idle wait
                uri == "/session/open" && session.method == Method.POST ->
                    serveSessionOpen(session)
                // LONGEST WAIT /session/close: 0 ms
                uri == "/session/close" && session.method == Method.POST ->
                    serveSessionClose(session)
                // LONGEST WAIT /session/close-all: 0 ms
                uri == "/session/close-all" && session.method == Method.POST ->
                    serveSessionCloseAll()
                // LONGEST WAIT /session/list: 0 ms
                uri == "/session/list" && session.method == Method.POST ->
                    serveSessionList()
                // LONGEST WAIT /session/renew-activation: 500 ms — a 0.5 s idle wait
                uri == "/session/renew-activation" && session.method == Method.POST ->
                    serveSessionRenewActivation(session)
                // LONGEST WAIT /session/launch-app: 500 ms — a 0.5 s idle wait
                uri == "/session/launch-app" && session.method == Method.POST ->
                    serveSessionAppLifecycle(session, terminate = false)
                // LONGEST WAIT /session/terminate-app: 500 ms — a 0.5 s idle wait
                uri == "/session/terminate-app" && session.method == Method.POST ->
                    serveSessionAppLifecycle(session, terminate = true)
                // LONGEST WAIT /session/relaunch-app: 500 ms — a 0.5 s idle wait
                uri == "/session/relaunch-app" && session.method == Method.POST ->
                    serveSessionRelaunchApp(session)
                else -> serveNotImplemented(uri, session.method.name)
            }
        } catch (e: Throwable) {
            val body = RunnerWire.internalErrorBody(
                e.message ?: e.javaClass.simpleName,
                e.javaClass.name,
            )
            newFixedLengthResponse(Response.Status.INTERNAL_ERROR, "application/json", body)
        }
        android.util.Log.i(
            RouteLog.TAG,
            RouteLog.line(
                uri,
                response.status.requestStatus,
                android.os.SystemClock.elapsedRealtime() - arrived,
                RouteLog.current.get(),
            ),
        )
        // a host that sees this sends the frame it aimed at and lets the
        // check before the touch stand in for a second reading
        response.addHeader(RouteLog.AIM_HEADER, "frame")
        // the same stages, for the host's SMIX_TIMING
        RouteLog.current.get()?.stagesText()?.takeIf { it.isNotEmpty() }?.let {
            response.addHeader(RouteLog.STAGES_HEADER, it)
        }
        RouteLog.current.remove()
        return response
    }

    /// A route's clock, kept where the request's log line can read it.
    internal fun routeClock(path: String): RouteClock = routeClock(RouteLimits.of(path))

    /// The same for a route whose limit comes from its request.
    internal fun routeClock(limitMs: Long): RouteClock =
        RouteClock(limitMs).also { RouteLog.current.set(it) }

    /// A clock with no limit, for a route that has none and still says
    /// where its time went, in its log line and its stages header.
    internal fun stageTimer(): RouteClock = routeClock(Long.MAX_VALUE)

    /// Wait until the screen has sent no accessibility event for `ms`, as
    /// stage `idle` of this request's clock.
    ///
    /// Not after a touch or a key: a route that puts input in answers once
    /// it is in, and the host waits where it reads. Measured on the fixture
    /// with every route timed, this wait was ~0 ms after a swipe, a long
    /// press, a key combination or a rotation, and 280-490 ms after a
    /// double tap or a key, which the effect of the input itself produced.
    internal fun idle(ms: Long) {
        (RouteLog.current.get() ?: stageTimer()).timed("idle") { device.waitForIdle(ms) }
    }

    // ---- /session/* ------------------------------------------------------
    //
    // Minimal session surface so the Kotlin SDK (driving through the FFI
    // session API → smix-runner-client) can talk to the Android runner.
    // Sessions on iOS cache an XCUIApplication binding to kill the
    // activation storm; Android has no per-request activation to
    // suppress, so a session here is pure bookkeeping: an id ↔ bundleId
    // binding that the lifecycle routes (launch/terminate/relaunch) act
    // on via the same shell-exec pathway /foreground uses.

    internal val sessions = SessionTable()

    internal val fieldNotes = FieldNotes()

    // The body was already consumed at the top of `serve` — NanoHTTPD
    // can only parse it once, and it MUST be consumed there so the next
    // request on this keep-alive connection is not prefixed with it.
    internal fun readBodyString(session: IHTTPSession): String {
        val body = drainedBody.get()
        if (!body.isNullOrEmpty()) return body
        return session.queryParameterString ?: "{}"
    }

    internal fun errorJson(status: Response.Status, kind: String, message: String): Response {
        val body = RunnerWire.errorBody(kind, message)
        return newFixedLengthResponse(status, "application/json", body)
    }

    private fun serveNotImplemented(uri: String, method: String): Response {
        val body = RunnerWire.notImplementedBody(uri, method)
        return newFixedLengthResponse(
            Response.Status.NOT_IMPLEMENTED,
            "application/json",
            body,
        )
    }
}
