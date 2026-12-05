package dev.smix.runner

import android.app.UiAutomation
import android.graphics.Rect
import org.json.JSONArray
import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

internal fun SmixHttpServer.serveSystemPopups(session: IHTTPSession): Response {
    // Walk UiAutomation.windows and classify each as
    // A popup is a window belonging to somebody other than the app
    // under test with something in it to press. `?app=<pkg>` names
    // the app; without it the focused application window stands in,
    // which is the only thing this route can read when nobody said.
    val automation = instrumentation.automation
    val app = appUnderTest(session)
    val popupsArr = JSONArray()
    var idx = 0
    for (window in automation.windows) {
        val root = window.root ?: continue
        try {
            if (!WindowRules.isForeignPopup(
                    window.type,
                    root.packageName?.toString(),
                    PopupClassifier.hasPressable(root),
                    window.isActive || window.isFocused,
                    app,
                )
            ) {
                continue
            }
            val title = PopupClassifier.findTitle(root)
            val body = PopupClassifier.findBody(root, title)
            val buttons = PopupClassifier.collectButtons(root)
            val popupId = "android-popup-$idx"
            idx += 1
            popupsArr.put(
                PopupWire.popupEntry(
                    popupId,
                    root.packageName?.toString() ?: "",
                    title,
                    body,
                    buttons,
                ),
            )
        } finally {
            root.recycle()
        }
    }
    val body = RunnerWire.popupsBody(popupsArr)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

internal fun SmixHttpServer.serveSystemPopupAction(session: IHTTPSession): Response {
    // OK MEANS: action-performed — the button's ACTION_CLICK
    // reported that it ran. The popup going away is the caller's
    // next look.
    val (popupId, buttonId) = RunnerWire.decodeSystemPopupAction(readBodyString(session))
    // The same predicate the listing used, or the ids would count a
    // different set of windows than the one the caller read from.
    val actionApp = appUnderTest(session)
    // Re-walk to find the popup + button (mirror swift smix-runner
    // re-resolve semantics — stale ids surface as ok:false).
    val automation = instrumentation.automation
    var idx = 0
    var clicked = false
    for (window in automation.windows) {
        val root = window.root ?: continue
        try {
            if (!WindowRules.isForeignPopup(
                    window.type,
                    root.packageName?.toString(),
                    PopupClassifier.hasPressable(root),
                    window.isActive || window.isFocused,
                    actionApp,
                )
            ) {
                continue
            }
            val currentId = "android-popup-$idx"
            idx += 1
            if (currentId != popupId) continue
            // Find button matching button_id (we use Compose testTag /
            // viewIdResourceName as button_id).
            val target = PopupClassifier.findButton(root, buttonId) ?: continue
            try {
                val rect = Rect()
                target.getBoundsInScreen(rect)
                if (rect.width() > 0 && rect.height() > 0) {
                    input.press(rect.centerX(), rect.centerY())
                    clicked = true
                }
            } finally {
                target.recycle()
            }
            break
        } finally {
            root.recycle()
        }
    }
    val body = RunnerWire.popupActionBody(clicked, popupId, buttonId)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}
