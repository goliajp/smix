package dev.smix.runner

import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse
import org.json.JSONObject

internal fun SmixHttpServer.serveWindowSize(session: IHTTPSession): Response {
    // OK MEANS: outcome — the app's window reads back from the window manager at the size asked for; otherwise the body names the size it reads back at (the app or the system kept another).
    val req = try {
        WindowResize.Request.decode(readBodyString(session))
    } catch (e: IllegalArgumentException) {
        return errorJson(Response.Status.BAD_REQUEST, "bad_request", e.message ?: "bad window-size request")
    }
    val clock = routeClock("/window-size")
    val density = instrumentation.targetContext.resources.displayMetrics.density
    val dp = { px: Int -> WindowResize.dp(px, density) }
    val display = clock.stage("display") {
        WindowResize.readDisplay(shellOutput("dumpsys window displays", clock.leftMs()))
    } ?: return errorJson(
        Response.Status.INTERNAL_ERROR,
        "display_unread",
        if (clock.spent) clock.saw() else "`dumpsys window displays` did not give the display's app area and smallest window",
    )
    val min = display.minSideDp
    if (req.widthDp < min || req.heightDp < min) {
        return errorJson(
            Response.Status.CONFLICT,
            "below_minimum",
            "${req.widthDp}x${req.heightDp} dp is smaller than this display lets a window be: $min dp a side",
        )
    }
    val list = { left: Long -> WindowResize.findTask(shellOutput("am stack list", left), req.pkg) }
    val task = clock.stage("task") { list(clock.leftMs()) } ?: return errorJson(
        Response.Status.NOT_FOUND,
        "no_window",
        if (clock.spent) clock.saw() else "${req.pkg ?: "no app"} has no visible window to resize",
    )
    if (!task.freeform) {
        return errorJson(
            Response.Status.CONFLICT,
            "not_a_desktop_window",
            "${task.pkg} fills the display rather than sitting in a desktop window, so it has no window size to set",
        )
    }
    val area = display.appArea
    val to = WindowResize.place(
        task.bounds,
        WindowResize.px(req.widthDp, density),
        WindowResize.px(req.heightDp, density),
        area,
    ) ?: return errorJson(
        Response.Status.CONFLICT,
        "larger_than_display",
        "${req.widthDp}x${req.heightDp} dp does not fit this display's app area of ${dp(area.width)}x${dp(area.height)} dp",
    )
    clock.stage("resize") { runShellCommand(WindowResize.resizeCommand(task, to)) }
    val held = clock.stage("readback") {
        // a look's own limit is not what is left of the poll: a limit of 0 would wait without end
        Poll.untilItStays(
            clock.budget(RESIZE_ARRIVES_MS),
            100,
            StaysRule.WINDOW_SIZE_STAYS_MS.toLong(),
            { list(LOOK_SHELL_MS) },
            { it?.bounds == to },
        )
    }
    val seen = held?.last
    if (seen == null) {
        return errorJson(
            Response.Status.INTERNAL_ERROR,
            "window_gone",
            if (clock.spent) clock.saw() else "${task.pkg}'s window was not there to read back after the resize",
        )
    }
    val verdict = StaysRule.verdict(held) { "${it?.bounds}" }
    val body = RunnerWire.windowSizeBody(
        ok = verdict.ok,
        widthDp = dp(seen.bounds.width),
        heightDp = dp(seen.bounds.height),
        pkg = seen.pkg,
        previous = held.before?.let {
            EarlierWindow(dp(it.bounds.width), dp(it.bounds.height), it.bounds == seen.bounds)
        },
    )
    val marked = StaysRule.mark(JSONObject(body), StaysRule.WINDOW_SIZE_STAYS_MS, held)
    return newFixedLengthResponse(Response.Status.OK, "application/json", marked.toString())
}

internal fun SmixHttpServer.serveWindowBounds(session: IHTTPSession): Response {
    // OK MEANS: reading — the window manager's own bounds for the app's desktop window, in px, and the display's size; nothing is changed.
    val req = try {
        WindowResize.Which.decode(readBodyString(session))
    } catch (e: IllegalArgumentException) {
        return errorJson(Response.Status.BAD_REQUEST, "bad_request", e.message ?: "bad window-bounds request")
    }
    val clock = routeClock("/window-bounds")
    val display = clock.stage("display") {
        WindowResize.readDisplaySize(shellOutput("dumpsys window displays", clock.leftMs()))
    } ?: return errorJson(
        Response.Status.INTERNAL_ERROR,
        "display_unread",
        if (clock.spent) clock.saw() else "`dumpsys window displays` did not give the display's size",
    )
    val task = clock.stage("task") {
        WindowResize.findTask(shellOutput("am stack list", clock.leftMs()), req.pkg)
    } ?: return errorJson(
        Response.Status.NOT_FOUND,
        "no_window",
        if (clock.spent) clock.saw() else "${req.pkg ?: "no app"} has no visible window",
    )
    if (!task.freeform) {
        return errorJson(
            Response.Status.CONFLICT,
            "not_a_desktop_window",
            "${task.pkg} fills the display rather than sitting in a desktop window, so it has no window of its own to show",
        )
    }
    WindowResize.notInThePicture(task)?.let {
        return errorJson(Response.Status.CONFLICT, "window_on_another_display", it)
    }
    val body = RunnerWire.windowBoundsBody(task.pkg, task.bounds, display)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}
