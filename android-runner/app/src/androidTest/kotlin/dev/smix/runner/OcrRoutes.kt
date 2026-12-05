package dev.smix.runner

import android.app.UiAutomation
import android.graphics.Rect
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import java.util.concurrent.CountDownLatch as JCountDownLatch
import java.util.concurrent.TimeUnit
import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

internal fun SmixHttpServer.serveFindTextByOcr(session: IHTTPSession): Response {
    // OK MEANS: reading — this answers where some text is and acts
    // on nothing. `found` carries the answer; there is no act to
    // succeed or fail.
    // locales + recognition_level are iOS-specific Apple Vision args;
    // the ML Kit Latin script package handles ASCII/Latin universally
    // so they are accepted but ignored here. Dedicated CJK packages
    // can be added when the app under test needs them
    // (text-recognition-chinese / japanese / korean / devanagari
    // packages add ~10MB each).
    val target = RunnerWire.decodeOcrTarget(readBodyString(session))

    val bitmap = pacedScreenshot()
        ?: return errorJson(
            Response.Status.INTERNAL_ERROR,
            "screenshot_failed",
            "UiAutomation.takeScreenshot returned null",
        )
    val width = bitmap.width
    val height = bitmap.height

    val recognizer = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)
    val image = InputImage.fromBitmap(bitmap, /* rotationDegrees = */ 0)

    // ML Kit is callback-based; block this thread until result lands.
    val latch = JCountDownLatch(1)
    var matchedRect: Rect? = null
    var error: Throwable? = null
    recognizer.process(image)
        .addOnSuccessListener { result ->
            try {
                val lowerTarget = target.lowercase()
                for (block in result.textBlocks) {
                    for (line in block.lines) {
                        if (line.text.lowercase().contains(lowerTarget)) {
                            matchedRect = line.boundingBox
                            return@addOnSuccessListener
                        }
                    }
                }
            } finally {
                latch.countDown()
            }
        }
        .addOnFailureListener { e ->
            error = e
            latch.countDown()
        }
        .addOnCompleteListener {
            // safety: ensure latch released even on exception in success
            if (latch.count > 0) latch.countDown()
        }
    latch.await(5, TimeUnit.SECONDS)
    bitmap.recycle()

    error?.let {
        return errorJson(
            Response.Status.INTERNAL_ERROR,
            "ocr_failed",
            "ML Kit text recognition: ${it.message}",
        )
    }

    val rect = matchedRect
    val body = if (rect != null && width > 0 && height > 0) {
        RunnerWire.ocrFoundBody(rect.left, rect.top, rect.right, rect.bottom, width, height)
    } else {
        RunnerWire.ocrNotFoundBody()
    }
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}
