package dev.smix.runner

import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

internal fun SmixHttpServer.serveSessionOpen(session: IHTTPSession): Response {
    // OK MEANS: bookkeeping — a session id was bound to a bundle id. Sessions on Android are
    // record-keeping: there is no per-request activation here for
    // them to succeed or fail at.
    val req = RunnerWire.decodeSessionOpen(readBodyString(session))
    if (req.bundleId.isEmpty()) {
        return sessionError(
            Response.Status.BAD_REQUEST,
            RunnerWire.sessionBadRequestBody("bundleId must be a non-empty string"),
        )
    }
    // iOS semantics: activate:true → foreground the target once,
    // synchronously, before returning; activatedOnce mirrors it.
    if (req.activate) {
        startApp(req.bundleId)?.let { return noLauncher(it) }
        idle(500)
    }
    val entry = sessions.open(req.bundleId, activated = req.activate)
    val body = RunnerWire.sessionOpenBody(entry.sessionId, req.activate, entry.openedAtMs)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

internal fun SmixHttpServer.serveSessionClose(session: IHTTPSession): Response {
    // OK MEANS: bookkeeping — a session id was released. Sessions on Android are
    // record-keeping: there is no per-request activation here for
    // them to succeed or fail at.
    val sid = RunnerWire.decodeSessionId(readBodyString(session))
    if (sid.isEmpty()) {
        return sessionError(
            Response.Status.BAD_REQUEST,
            RunnerWire.sessionBadRequestBody("sessionId must be a non-empty string"),
        )
    }
    sessions.close(sid)
    return newFixedLengthResponse(
        Response.Status.OK,
        "application/json",
        RunnerWire.sessionCloseBody(),
    )
}

internal fun SmixHttpServer.serveSessionCloseAll(): Response {
    // OK MEANS: bookkeeping — every session id was released. Sessions on Android are
    // record-keeping: there is no per-request activation here for
    // them to succeed or fail at.
    val closed = sessions.closeAll()
    return newFixedLengthResponse(
        Response.Status.OK,
        "application/json",
        RunnerWire.sessionCloseAllBody(closed),
    )
}

internal fun SmixHttpServer.serveSessionList(): Response {
    // OK MEANS: bookkeeping — the runner's own session table was read. Sessions on Android are
    // record-keeping: there is no per-request activation here for
    // them to succeed or fail at.
    return newFixedLengthResponse(
        Response.Status.OK,
        "application/json",
        RunnerWire.sessionListBody(sessions.list()),
    )
}

internal fun SmixHttpServer.serveSessionRenewActivation(session: IHTTPSession): Response {
    // OK MEANS: bookkeeping — a session id was refreshed. Sessions on Android are
    // record-keeping: there is no per-request activation here for
    // them to succeed or fail at.
    val sid = RunnerWire.decodeSessionId(readBodyString(session))
    if (sid.isEmpty()) {
        return sessionError(
            Response.Status.BAD_REQUEST,
            RunnerWire.sessionBadRequestBody("sessionId must be a non-empty string"),
        )
    }
    val entry = sessions.renewActivation(sid) ?: return sessionError(
        Response.Status.NOT_FOUND,
        RunnerWire.sessionNotFoundBody("unknown session id"),
    )
    startApp(entry.bundleId)?.let { return noLauncher(it) }
    idle(500)
    return newFixedLengthResponse(
        Response.Status.OK,
        "application/json",
        RunnerWire.sessionRenewBody(activated = true),
    )
}

internal fun SmixHttpServer.serveSessionAppLifecycle(session: IHTTPSession, terminate: Boolean): Response {
    // OK MEANS: bookkeeping — a session id was resolved and the lifecycle command handed to the shell. Sessions on Android are
    // record-keeping: there is no per-request activation here for
    // them to succeed or fail at.
    // Body carries sessionId (+ args/env/waitFor*Ms, accepted and
    // ignored — XCUITest launch-injection has no `am` equivalent).
    val sid = RunnerWire.decodeSessionId(readBodyString(session))
    if (sid.isEmpty()) {
        return sessionError(
            Response.Status.BAD_REQUEST,
            RunnerWire.sessionBadRequestBody("sessionId must be a non-empty string"),
        )
    }
    val entry = sessions.get(sid) ?: return sessionError(
        Response.Status.NOT_FOUND,
        RunnerWire.sessionNotFoundBody("unknown session id"),
    )
    val start = System.currentTimeMillis()
    if (terminate) {
        runShellCommand(RunnerWire.terminateAppCommand(entry.bundleId))
    } else {
        startApp(entry.bundleId)?.let { return noLauncher(it) }
    }
    idle(500)
    val wallMs = System.currentTimeMillis() - start
    return newFixedLengthResponse(
        Response.Status.OK,
        "application/json",
        RunnerWire.sessionLifecycleBody(true, wallMs),
    )
}

internal fun SmixHttpServer.serveSessionRelaunchApp(session: IHTTPSession): Response {
    // OK MEANS: bookkeeping — a session id was resolved and the app relaunched through the shell path /foreground uses. Sessions on Android are
    // record-keeping: there is no per-request activation here for
    // them to succeed or fail at.
    val sid = RunnerWire.decodeSessionId(readBodyString(session))
    if (sid.isEmpty()) {
        return sessionError(
            Response.Status.BAD_REQUEST,
            RunnerWire.sessionBadRequestBody("sessionId must be a non-empty string"),
        )
    }
    val entry = sessions.get(sid) ?: return sessionError(
        Response.Status.NOT_FOUND,
        RunnerWire.sessionNotFoundBody("unknown session id"),
    )
    val start = System.currentTimeMillis()
    runShellCommand(RunnerWire.terminateAppCommand(entry.bundleId))
    startApp(entry.bundleId)?.let { return noLauncher(it) }
    idle(500)
    val wallMs = System.currentTimeMillis() - start
    return newFixedLengthResponse(
        Response.Status.OK,
        "application/json",
        RunnerWire.sessionRelaunchBody(true, wallMs),
    )
}

private fun SmixHttpServer.sessionError(status: Response.Status, body: String): Response =
    newFixedLengthResponse(status, "application/json", body)

/// Starts the package's launcher activity, a phone's before a TV's;
/// with none to start, returns why and starts nothing.
/// (`getLaunchIntentForPackage` knows no TV launcher.) The runner
/// cannot be up while the user is locked, so the query is not a lock
/// check: that is the host's, before a runner exists.
internal fun SmixHttpServer.startApp(bundleId: String): String? {
    val pm = instrumentation.targetContext.packageManager
    val activity = RunnerWire.LAUNCHER_CATEGORIES.firstNotNullOfOrNull { category ->
        val main = android.content.Intent(android.content.Intent.ACTION_MAIN)
            .addCategory(category)
            .setPackage(bundleId)
        pm.queryIntentActivities(main, 0).firstOrNull()?.activityInfo?.name
    } ?: return RunnerWire.noLauncherSaw(bundleId)
    runShellCommand(RunnerWire.foregroundCommand(bundleId, RunnerWire.launcherActivity(bundleId, activity)))
    return null
}

private fun SmixHttpServer.noLauncher(saw: String): Response =
    sessionError(Response.Status.CONFLICT, RunnerWire.errorBody("no_launcher", saw))

internal fun SmixHttpServer.shellOutput(cmd: String, limitMs: Long): String {
    val pfd = instrumentation.automation.executeShellCommand(cmd)
    try {
        return ShellLimit.read(cmd, java.io.FileInputStream(pfd.fileDescriptor), limitMs) { pfd.close() }
    } finally {
        pfd.close()
    }
}

internal fun SmixHttpServer.runShellCommand(cmd: String) {
    val pfd = instrumentation.automation.executeShellCommand(cmd)
    try {
        // Drained so the command has finished before this returns, and
        // stopped if it has not within its limit.
        ShellLimit.drain(cmd, java.io.FileInputStream(pfd.fileDescriptor)) { pfd.close() }
    } finally {
        pfd.close()
    }
}
