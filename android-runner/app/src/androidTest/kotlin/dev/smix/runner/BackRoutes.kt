package dev.smix.runner

import android.view.KeyEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

internal fun SmixHttpServer.serveBack(): Response {
    // OK MEANS: outcome — the screen that was on before the key is
    // not the screen that is on after it. `UiDevice.pressBack()`'s
    // own boolean answers a third question (its bytecode is
    // `sendKeyAndWaitForEvent(KEYCODE_BACK, 0, TYPE_WINDOW_CONTENT_CHANGED, 1000)`,
    // so the status bar's clock can carry it and a navigation that
    // lands late cannot), which is why the key goes in by plain
    // injection here and the answer is read afterwards. The
    // injection result is reported as `injected`, never as `ok`.
    val clock = routeClock("/back")
    val still = BeforeSettle(BACK_STILL_MS)
    val before = clock.stage("before") {
        awaitStillScreen(still, clock.budget(BACK_BEFORE_MS))
    }
    val deepBefore = clock.stage("deepBefore") {
        var last = readScreen(deep = true)
        var steady: ScreenReading? = null
        for (attempt in 1..DEEP_STEADY_TRIES) {
            val next = readScreen(deep = true)
            steady = steadyDeepReading(last, next)
            if (steady != null) break
            last = next
        }
        steady
    }
    val injected = input.key(KeyEvent.KEYCODE_BACK)
    val settle = BackSettle(before)
    val started = android.os.SystemClock.elapsedRealtime()
    var looks = 0
    val verdict = if (!injected) {
        BackSettle.Verdict.NotInjected
    } else {
        // A stage the route's limit left no time for looked at
        // nothing, and "the screen never changed" needs a look.
        val bounded = clock.stage("settle") {
            awaitBackVerdict(settle, clock.budget(BACK_SETTLE_MS)) { looks += 1 }
        } ?: BackSettle.Verdict.CouldNotSee
        if (bounded == BackSettle.Verdict.GaveUp) {
            clock.stage("deep") { deepVerdict(deepBefore, readScreen(deep = true)) }
                ?: BackSettle.Verdict.CouldNotSee
        } else {
            bounded
        }
    }
    val took = android.os.SystemClock.elapsedRealtime() - started
    val body = RunnerWire.backBody(
        ok = verdict.ok,
        settledBy = verdict.settledBy,
        saw = "${settle.saw()} deepBefore=${deepBefore?.brief() ?: "<unsteady>"} " +
            "beforeLooks=${still.looks} looks=$looks tookMs=$took " +
            "budgetMs=$BACK_SETTLE_MS ${clock.stagesText()}",
        injected = injected,
    )
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

/// Look until the verdict lands or the budget is spent.
///
/// 50ms polls over 2s, the same cadence and budget the iOS runner
/// settled on for the same question — its notes record that looking
/// less often (250ms) was measured and was worse.
private fun SmixHttpServer.awaitBackVerdict(settle: BackSettle, budgetMs: Long, looked: () -> Unit): BackSettle.Verdict {
    val deadline = android.os.SystemClock.elapsedRealtime() + budgetMs
    while (true) {
        Thread.sleep(BACK_POLL_MS)
        looked()
        val started = android.os.SystemClock.elapsedRealtime()
        settle.observeStartedAt(readScreen(), started, deadline)?.let { return it }
    }
}

/// Look until the screen has held still for `BACK_STILL_MS`, or
/// `null` when the budget is spent first.
private fun SmixHttpServer.awaitStillScreen(still: BeforeSettle, budgetMs: Long): ScreenReading? {
    val deadline = android.os.SystemClock.elapsedRealtime() + budgetMs
    while (true) {
        val started = android.os.SystemClock.elapsedRealtime()
        still.observe(readScreen(), started)?.let { return it }
        if (started >= deadline) return null
        Thread.sleep(BACK_POLL_MS)
    }
}

/// One look at everything on screen.
///
/// No window is chosen. Picking one — active, then focused, then
/// topmost — was the first version, and measured on emulator-5554
/// the pick moved between two looks 50ms apart: three runs of the
/// same script called one back key `packageLeft`, `gaveUp` and
/// `couldNotSee`. Hashing the whole set removes the choice, and
/// `currentPackageName` is read once, as a reading rather than as a
/// decision about which window matters.
private fun SmixHttpServer.readScreen(deep: Boolean = false): Reading {
    // The whole-tree reading is for seeing inside the app's windows;
    // windows arriving and leaving are the bounded reading's to see.
    // Leaving the status bar out keeps a notification landing during
    // the wait from reading as the key's doing.
    val windows = instrumentation.automation.windows.filter {
        !deep || it.type == AccessibilityWindowInfo.TYPE_APPLICATION
    }
    if (windows.isEmpty()) return Reading.Unreadable
    // A window whose root will not read stays in the reading, with
    // the parts that did not read left empty. Dropping it is what
    // N1 was: `uiAutomation.windows` lists a window whose root
    // comes back null, so a look that missed the app's window and a
    // look taken after the app's window left produced the same
    // reading, and `/back` answered "the screen changed" on a
    // screen the app had never left. The walk next door
    // (`readWindowRows`) has always kept the row and left the
    // package null; this one now does the same.
    //
    // By id, because a window's id outlives the layer order that a
    // transition shuffles.
    val readings = windows.sortedBy { it.id }.map { window ->
        val application = window.type == AccessibilityWindowInfo.TYPE_APPLICATION
        val root = window.root
        if (root == null) {
            WindowReading(window.id, pkg = null, structure = null, application = application)
        } else {
            try {
                // The package is read from the root already in
                // hand. `UiDevice.currentPackageName` would name
                // the one in front, and it waits for the screen to
                // go idle to do it — ten seconds, measured, on a
                // screen with a label ticking five times a second,
                // which is the very screen this route has to answer
                // for.
                WindowReading(
                    window.id,
                    pkg = root.packageName?.toString(),
                    structure = if (deep) {
                        structureHash(root, DEEP_WINDOW_BUDGET, Int.MAX_VALUE, fresh = true)
                    } else {
                        structureHash(root, STRUCTURE_WINDOW_BUDGET, STRUCTURE_DEPTH_CAP, fresh = false)
                    },
                    application = application,
                )
            } finally {
                root.recycle()
            }
        }
    }
    return Reading.Screen(ScreenReading(readings))
}

/// A hash of which nodes are under `root` — not of what they say.
///
/// Text is left out on purpose: a clock, a spinner or a countdown
/// changes text on every frame while nothing has gone back, and
/// that is precisely the shape `pressBack()`'s boolean gets wrong.
/// Bounded because this runs every 50ms: four levels and a shared
/// budget of 120 nodes across every window are enough to tell two
/// screens apart and cheap enough to ask for forty times in a row.
///
/// `fresh` refreshes every node before reading it. The accessibility
/// cache hands back children as they were when last fetched, and
/// refreshing the root does not reach them: measured on the fixture's
/// nav screen, a whole-tree walk took 12ms and read the detail that a
/// back had just closed as still there.
internal fun SmixHttpServer.structureHash(root: AccessibilityNodeInfo, budget: Int, depthCap: Int, fresh: Boolean): Int {
    var hash = 17
    var seen = 0
    fun walk(node: AccessibilityNodeInfo, depth: Int) {
        if (seen >= budget) return
        seen += 1
        if (fresh && !node.refresh()) {
            // gone between the parent's read and this one
            hash = hash * 31 + 1
            return
        }
        val name = node.viewIdResourceName ?: node.className?.toString() ?: ""
        hash = hash * 31 + name.hashCode()
        hash = hash * 31 + node.childCount
        if (depth >= depthCap) return
        for (i in 0 until node.childCount) {
            if (seen >= budget) return
            val child = node.getChild(i) ?: continue
            try {
                walk(child, depth + 1)
            } finally {
                child.recycle()
            }
        }
    }
    walk(root, 0)
    return hash
}
