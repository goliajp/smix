package dev.smix.runner

import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

internal fun SmixHttpServer.serveForeground(session: IHTTPSession): Response {
    // OK MEANS: outcome — the named package owns the foreground
    // afterwards, read from `currentPackageName`. Running an `am
    // start` and reporting success is a different claim: the
    // activity can fail to start, and the shell says so on a channel
    // this route was not reading.
    // smix wire (HttpRunnerClient.foreground) sends {bundleId} per
    // iOS swift /foreground convention. Mirror that shape.
    val bundleId = RunnerWire.decodeForeground(readBodyString(session))
    val clock = routeClock("/foreground")
    startApp(bundleId)?.let {
        val body = RunnerWire.foregroundBody(false, bundleId, it, "no_launcher")
        return newFixedLengthResponse(Response.Status.OK, "application/json", body)
    }
    idle(500)
    // An activity takes a moment to come forward, so this is a
    // deadline on something that has usually already happened.
    val current = clock.stage("arrives") {
        Poll.until(clock.budget(FOREGROUND_ARRIVES_MS), 50, { device.currentPackageName }, { it == bundleId })
    }
    val body = RunnerWire.foregroundBody(
        current == bundleId,
        bundleId,
        "foreground=${current ?: "<none>"}",
    )
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}
