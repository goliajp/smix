package dev.smix.runner

import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

internal fun SmixHttpServer.serveSetOrientation(session: IHTTPSession): Response {
    // OK MEANS: outcome — the display is left in the rotation that
    // was asked for: `displayRotation` read it at every look for
    // ROTATION_STAYS_MS on end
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
    // display still at its old value. It can also be undone: one read of
    // the rotation asked for answered yes while every screenshot of the
    // next 15 s was the other way up, so the rotation has to stay
    val held = clock.stage("rotation") {
        Poll.untilItStays(clock.budget(ROTATION_ARRIVES_MS), 50, ROTATION_STAYS_MS, { device.displayRotation }, { it == want })
    }
    val rotation = held?.last ?: -1
    val stayed = held?.stayed == true
    val saw = if (stayed) null else Orientation.didNotTakeSaw(
        held?.last, want, device.currentPackageName,
        Orientation.requestedOf(shellOutput("dumpsys window displays", 2000)), held?.left ?: 0, held?.before,
    )
    val body = RunnerWire.setOrientationBody(stayed, orientation, rotation, saw, held?.before)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}
