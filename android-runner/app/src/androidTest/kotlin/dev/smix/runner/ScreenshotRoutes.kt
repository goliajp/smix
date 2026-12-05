package dev.smix.runner

import android.app.UiAutomation
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

/**
 * Take a screenshot through the pacer: wait out the interval floor,
 * shoot, and record the wall time (and any failure, which opens the
 * pacer's circuit). Returns null on a failed capture, same as the
 * raw call. A backpressure decision still waits here rather than
 * erroring, so the caller's contract is unchanged.
 */
internal fun SmixHttpServer.pacedScreenshot(): android.graphics.Bitmap? {
    when (val d = screenshotPacer.computeWait()) {
        is PacerDecision.Wait -> if (d.ms > 0) Thread.sleep(d.ms)
        is PacerDecision.Backpressure -> Thread.sleep(d.retryAfterMs)
    }
    val start = android.os.SystemClock.elapsedRealtime()
    val bmp = instrumentation.automation.takeScreenshot()
    screenshotPacer.record(
        android.os.SystemClock.elapsedRealtime() - start,
        failed = bmp == null,
    )
    return bmp
}

/**
 * `GET /screenshot` — the whole screen as PNG bytes.
 *
 * The same wire contract the iOS runner has served all along: raw
 * bytes with `image/png`, and a 503 when the capture produced
 * nothing, which is a different thing from a screen that is blank.
 * There was no such route here, so `smix tap --then-screenshot`
 * answered `501 not_implemented` on Android while the very same
 * capture was already being taken for OCR one function above.
 *
 * Through the pacer, like every other capture in this process: a
 * caller alternating frames and OCR otherwise contends with
 * UiAutomator through two different doors.
 */
internal fun SmixHttpServer.serveScreenshot(): Response {
    val bitmap = pacedScreenshot()
        ?: return errorJson(
            Response.Status.SERVICE_UNAVAILABLE,
            "screenshot_failed",
            "UiAutomation.takeScreenshot returned null. The screen was not " +
                "photographed, which is not the same as a screen with " +
                "nothing on it.",
        )
    val bytes = java.io.ByteArrayOutputStream().use { out ->
        bitmap.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, out)
        bitmap.recycle()
        out.toByteArray()
    }
    return newFixedLengthResponse(
        Response.Status.OK,
        "image/png",
        ByteArrayInputStream(bytes),
        bytes.size.toLong(),
    )
}
