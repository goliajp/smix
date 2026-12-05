package dev.smix.runner

import android.view.KeyEvent
import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

internal fun SmixHttpServer.servePressKey(session: IHTTPSession): Response {
    // OK MEANS: injected — the key's down and up both went in. This
    // route used to discard that boolean and
    // answer `status: ok` to everything, so a key that never went in
    // and a key that did read identically to the host.
    val key = RunnerWire.decodePressKey(readBodyString(session))
    val code = KeyMap.androidKeyCode(key) ?: return errorJson(
        Response.Status.BAD_REQUEST,
        "unknown_key",
        "no Android KeyEvent mapping for '$key'",
    )
    val injected = input.key(code)
    val body = RunnerWire.pressKeyBody(injected, key, code)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

internal fun SmixHttpServer.servePressKeyCombo(session: IHTTPSession): Response {
    // OK MEANS: injected — the key's down and up went in with the modifiers' meta state; what the app did with the shortcut is the caller's next assertion.
    val combo = try {
        RunnerWire.decodeKeyCombo(readBodyString(session))
    } catch (e: IllegalArgumentException) {
        return errorJson(Response.Status.BAD_REQUEST, "bad_request", e.message ?: "bad key combination")
    }
    val code = android.view.KeyEvent.keyCodeFromString("KEYCODE_${combo.key}")
    if (code == android.view.KeyEvent.KEYCODE_UNKNOWN) {
        return errorJson(Response.Status.BAD_REQUEST, "unknown_key", "no Android KeyEvent named KEYCODE_${combo.key}")
    }
    var meta = 0
    if (combo.ctrl) meta = meta or android.view.KeyEvent.META_CTRL_ON or android.view.KeyEvent.META_CTRL_LEFT_ON
    if (combo.shift) meta = meta or android.view.KeyEvent.META_SHIFT_ON or android.view.KeyEvent.META_SHIFT_LEFT_ON
    if (combo.alt) meta = meta or android.view.KeyEvent.META_ALT_ON or android.view.KeyEvent.META_ALT_LEFT_ON
    if (combo.meta) meta = meta or android.view.KeyEvent.META_META_ON or android.view.KeyEvent.META_META_LEFT_ON
    val injected = input.key(code, meta)
    return newFixedLengthResponse(Response.Status.OK, "application/json", RunnerWire.keyComboBody(injected, combo, code))
}
