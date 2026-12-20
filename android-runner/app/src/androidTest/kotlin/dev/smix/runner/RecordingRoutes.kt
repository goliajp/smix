package dev.smix.runner

import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

internal fun SmixHttpServer.serveHealth(): Response {
    val body = RunnerWire.healthBody(SmixRunner.VERSION, startedAtMs)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

// ---- recorder (v2.10-C2) ------------------------------------------
// /record/start begins capture; /record/poll drains accumulated IRAction
// JSON (streaming); /record/stop drains the remainder and deactivates.

internal fun SmixHttpServer.serveRecordStart(): Response {
    // OK MEANS: bookkeeping — the recorder started buffering. It
    // watches events; it does not act on the device.
    RecordBuffer.start()
    return newFixedLengthResponse(Response.Status.OK, "application/json", "{\"ok\":true}")
}

internal fun SmixHttpServer.serveRecordPoll(): Response = recordEventsResponse(RecordBuffer.poll())

// OK MEANS: bookkeeping — the buffer was drained and the recorder
// stopped. Above the function because it has no body to put a line
// inside.
internal fun SmixHttpServer.serveRecordStop(): Response = recordEventsResponse(RecordBuffer.stop())

private fun SmixHttpServer.recordEventsResponse(actions: List<String>): Response {
    // Each action is already an IRAction JSON object string.
    val body = "{\"events\":[" + actions.joinToString(",") + "]}"
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}
