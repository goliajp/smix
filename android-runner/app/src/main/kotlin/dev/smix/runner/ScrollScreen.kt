package dev.smix.runner

import org.json.JSONObject

/// POST /scroll-screen: one step of a bare scroll. `direction` is which way
/// it looks for content; the four numbers are the finger path that brings
/// it into view, read the way /swipe-at-norm-coord reads them. The host
/// computes the path, so no direction is turned into coordinates here.
object ScrollScreen {
    val DIRECTIONS = setOf("up", "down", "left", "right")

    data class Request(val direction: String, val path: RunnerWire.SwipeCoords)

    /// IllegalArgumentException for a direction that is none of the four,
    /// JSONException for a direction or a coordinate that is missing.
    fun decode(payload: String): Request {
        val direction = JSONObject(payload).getString("direction")
        require(direction in DIRECTIONS) {
            "expected one of up/down/left/right, got '$direction'"
        }
        return Request(direction, RunnerWire.decodeSwipeAtNormCoord(payload))
    }
}
