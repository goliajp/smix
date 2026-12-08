package dev.smix.runner

import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

internal fun SmixHttpServer.serveMouse(session: IHTTPSession): Response {
    // OK MEANS: injected — every mouse event went in, or for `away` the system dropped the exit because its pointer hovered no window (nothing was hovered); whether the app hovered, opened a menu or scrolled is the caller's next assertion.
    val gesture = try {
        MouseGesture.decode(readBodyString(session))
    } catch (e: IllegalArgumentException) {
        return errorJson(Response.Status.BAD_REQUEST, "bad_request", e.message ?: "bad mouse request")
    }
    val (w, h) = displaySize()
    val density = instrumentation.targetContext.resources.displayMetrics.density
    val injected = MouseInjector.inject(instrumentation.automation, gesture.timeline(w, h, density))
    val ok = gesture.done(injected)
    return newFixedLengthResponse(
        Response.Status.OK,
        "application/json",
        RunnerWire.mouseBody(ok, gesture.kind, injected),
    )
}

internal fun SmixHttpServer.servePinch(session: IHTTPSession): Response {
    // OK MEANS: injected — every motion event of both fingers went in; whether the app zoomed is the caller's next assertion.
    val gesture: PinchGesture
    val plan: PinchGesture.Plan
    try {
        gesture = PinchGesture.decode(readBodyString(session))
        val (w, h) = displaySize()
        val slop = android.view.ViewConfiguration.get(instrumentation.targetContext).scaledTouchSlop
        plan = gesture.plan(w, h, slop.toFloat())
    } catch (e: IllegalArgumentException) {
        return errorJson(Response.Status.BAD_REQUEST, "bad_request", e.message ?: "bad pinch request")
    }
    val ok = input.inject(gesture.timeline(plan))
    return newFixedLengthResponse(Response.Status.OK, "application/json", RunnerWire.pinchBody(ok, plan))
}

internal fun SmixHttpServer.serveDrag(session: IHTTPSession): Response {
    // OK MEANS: injected — the press, the move and the rest went in as one touch; whether anything moved is the caller's next assertion.
    val events = try {
        val (w, h) = displaySize()
        DragGesture.decode(readBodyString(session)).timeline(w, h)
    } catch (e: IllegalArgumentException) {
        return errorJson(Response.Status.BAD_REQUEST, "bad_request", e.message ?: "bad drag request")
    } catch (e: org.json.JSONException) {
        return errorJson(Response.Status.BAD_REQUEST, "bad_request", e.message ?: "bad drag request")
    }
    val ok = input.inject(events)
    return newFixedLengthResponse(Response.Status.OK, "application/json", RunnerWire.dragBody(ok))
}

/// One finger along `req`, shares of the display: the gesture of
/// /swipe-at-norm-coord, and of /scroll-screen through the same call.
private fun SmixHttpServer.swipeAlong(req: RunnerWire.SwipeCoords): Pair<Boolean, RunnerWire.SwipeQuad> {
    val (w, h) = displaySize()
    val q = RunnerWire.SwipeQuad(
        RunnerWire.normToPixel(req.fromNx, w),
        RunnerWire.normToPixel(req.fromNy, h),
        RunnerWire.normToPixel(req.toNx, w),
        RunnerWire.normToPixel(req.toNy, h),
    )
    return input.swipe(q.x1, q.y1, q.x2, q.y2) to q
}

internal fun SmixHttpServer.serveSwipeAtNormCoord(session: IHTTPSession): Response {
    // OK MEANS: injected — every event of the swipe went in.
    val (ok, q) = swipeAlong(RunnerWire.decodeSwipeAtNormCoord(readBodyString(session)))
    val body = RunnerWire.swipeAtNormCoordBody(ok, q)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

internal fun SmixHttpServer.serveScrollScreen(session: IHTTPSession): Response {
    // OK MEANS: injected — every event of the finger path went in, through the call /swipe-at-norm-coord makes; whether anything scrolled is the caller's next assertion.
    val req = try {
        ScrollScreen.decode(readBodyString(session))
    } catch (e: IllegalArgumentException) {
        return errorJson(Response.Status.BAD_REQUEST, "bad_direction", e.message ?: "bad direction")
    } catch (e: org.json.JSONException) {
        return errorJson(Response.Status.BAD_REQUEST, "bad_request", e.message ?: "bad scroll request")
    }
    val (ok, q) = swipeAlong(req.path)
    val body = RunnerWire.swipeAtNormCoordBody(ok, q)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}

internal fun SmixHttpServer.serveSwipeOnce(session: IHTTPSession): Response {
    // OK MEANS: injected — same call and same meaning as
    // /swipe-at-norm-coord. The scroll loop driving this re-reads the
    // tree afterwards, which is where "did anything move" is answered.
    val direction = RunnerWire.decodeSwipeOnce(readBodyString(session))
    val q = displaySize().let { (w, h) -> RunnerWire.swipeOnceCoords(direction, w, h) }
        ?: return errorJson(
            Response.Status.BAD_REQUEST,
            "bad_direction",
            "expected one of up/down/left/right, got '$direction'",
        )
    val ok = input.swipe(q.x1, q.y1, q.x2, q.y2)
    val body = RunnerWire.swipeOnceBody(ok, direction, q)
    return newFixedLengthResponse(Response.Status.OK, "application/json", body)
}
