package dev.smix.runner

import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

internal fun SmixHttpServer.serveSetOrientation(session: IHTTPSession): Response {
    // OK MEANS: outcome — the display is left in the rotation that
    // was asked for, read back from `displayRotation`
    val orientation = RunnerWire.decodeSetOrientation(readBodyString(session))
    val natural = Orientation.naturalIsLandscape(device.displayWidth, device.displayHeight, device.displayRotation)
    val want = Orientation.rotationFor(orientation, natural) ?: return errorJson(
        Response.Status.BAD_REQUEST,
        "bad_orientation",
        "expected portrait | landscapeLeft | landscapeRight | portraitUpsideDown, got '$orientation'",
    )
    when (Orientation.turnFor(want)) {
        Orientation.Turn.NATURAL -> device.setOrientationNatural()
        Orientation.Turn.LEFT -> device.setOrientationLeft()
        Orientation.Turn.RIGHT -> device.setOrientationRight()
        Orientation.Turn.SETTINGS -> Orientation.settingsCommands(want).forEach { runShellCommand(it) }
    }
    val clock = routeClock("/set-orientation")
    idle(800)
    // a rotation is a transition: the settings route in particular
    // takes a moment longer, and one read right after it caught the
    // display still at its old value
    val rotation = clock.stage("rotation") {
        Poll.until(clock.budget(ROTATION_ARRIVES_MS), 50, { device.displayRotation }, { it == want })
    } ?: -1
    val saw = if (rotation == want) null else Orientation.didNotTakeSaw(
        rotation, want, device.currentPackageName, Orientation.requestedOf(shellOutput("dumpsys window displays", 2000)),
    )
    val body = RunnerWire.setOrientationBody(rotation == want, orientation, rotation, saw)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}
