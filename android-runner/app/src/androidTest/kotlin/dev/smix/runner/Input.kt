package dev.smix.runner

import android.app.Instrumentation

/// Input the runner puts in itself: touches as touchscreen motion events
/// at their own times (a tap, a press held, a swipe, one- and two-finger
/// timelines) and keys.
///
/// Not through `UiDevice`'s own touches and keys: each waits for the app
/// before going in or between its events, so how long an action takes and
/// how fast a finger moves depend on how busy the app is. On a screen that
/// animates every frame, `pressKeyCode` and `pressBack` wait out a
/// ten-second idle budget before the key goes anywhere.
class Input(private val instrumentation: Instrumentation) {
    /// Key `code` down and up, with `meta` held, as a keyboard's key.
    fun key(code: Int, meta: Int = 0): Boolean {
        val now = android.os.SystemClock.uptimeMillis()
        fun event(action: Int) = android.view.KeyEvent(
            now, now, action, code, 0, meta,
            android.view.KeyCharacterMap.VIRTUAL_KEYBOARD, 0, 0, android.view.InputDevice.SOURCE_KEYBOARD,
        )
        val automation = instrumentation.automation
        return automation.injectInputEvent(event(android.view.KeyEvent.ACTION_DOWN), true) &&
            automation.injectInputEvent(event(android.view.KeyEvent.ACTION_UP), true)
    }

    /// An ordinary tap: down, then up one frame later. `UiDevice.click`
    /// holds the finger down 100 ms; a View button, a plain View with a
    /// click listener, a check box, a Compose button, `clickable`,
    /// `detectTapGestures`, `combinedClickable` and a button in a web page
    /// each took a press of 0, 20, 50 and 100 ms as one click and none as a
    /// long press. One frame rather than none keeps down and up apart in
    /// time and in frames, for code that reads a speed off the two.
    fun press(x: Int, y: Int): Boolean = hold(x, y, PRESS_MS)

    /// One finger from `(x1, y1)` to `(x2, y2)` over [SWIPE_MS], a move
    /// every frame, lifted where it stops: the iOS runner's swipe.
    /// `UiDevice.swipe` waited for the app to finish each of its 50 moves
    /// and stamped each with the time it went in, so a swipe took ~1.7 s
    /// on an idle fixture and left the finger at a fifth of the speed it
    /// has on iOS, which a list reads as a shorter fling. Each event here
    /// carries its planned time, however long it takes to go in.
    fun swipe(x1: Int, y1: Int, x2: Int, y2: Int): Boolean {
        val steps = (SWIPE_MS / FRAME_MS).toInt()
        fun at(i: Int) = PinchGesture.Point(
            x1 + (x2 - x1) * i.toFloat() / steps,
            y1 + (y2 - y1) * i.toFloat() / steps,
        )
        val moves = (1..steps).map { PinchGesture.Event(SWIPE_MS * it / steps, PinchGesture.Action.MOVE, listOf(at(it))) }
        return inject(
            listOf(PinchGesture.Event(0, PinchGesture.Action.DOWN, listOf(at(0)))) + moves +
                PinchGesture.Event(SWIPE_MS, PinchGesture.Action.UP, listOf(at(steps))),
        )
    }

    /// One finger down at `(x, y)`, up `ms` later, and nothing between.
    fun hold(x: Int, y: Int, ms: Long): Boolean {
        val at = PinchGesture.Point(x.toFloat(), y.toFloat())
        return inject(
            listOf(
                PinchGesture.Event(0, PinchGesture.Action.DOWN, listOf(at)),
                PinchGesture.Event(ms, PinchGesture.Action.UP, listOf(at)),
            ),
        )
    }

    /// Put a one- or two-finger timeline in as touchscreen motion events, each at
    /// its own time after the first. `UiDevice` has no multi-finger
    /// gesture at a point, so the events are built here. Stops at the
    /// first event that does not go in, after lifting what is down, so a
    /// failed gesture does not leave a finger on the screen.
    fun inject(events: List<PinchGesture.Event>): Boolean {
        val automation = instrumentation.automation
        val down = android.os.SystemClock.uptimeMillis()
        val props = Array(2) { i ->
            android.view.MotionEvent.PointerProperties().apply {
                id = i
                toolType = android.view.MotionEvent.TOOL_TYPE_FINGER
            }
        }
        var last: PinchGesture.Event? = null
        for (e in events) {
            val at = down + e.atMs
            val wait = at - android.os.SystemClock.uptimeMillis()
            if (wait > 0) android.os.SystemClock.sleep(wait)
            // each event is waited for: moves put in without waiting land
            // several to a frame, and Compose's transform detector, which
            // reads only a frame's last position, ended a pinch with a
            // slide run-up at 2.6x where it ends at 3.0x one move a frame
            if (!automation.injectInputEvent(motionEvent(down, at, e, props), true)) {
                last?.let { liftAfterFailure(down, it, props) }
                return false
            }
            last = e
        }
        return true
    }

    private fun motionEvent(
        down: Long,
        at: Long,
        e: PinchGesture.Event,
        props: Array<android.view.MotionEvent.PointerProperties>,
    ): android.view.MotionEvent {
        val action = when (e.action) {
            PinchGesture.Action.DOWN -> android.view.MotionEvent.ACTION_DOWN
            PinchGesture.Action.POINTER_DOWN -> android.view.MotionEvent.ACTION_POINTER_DOWN or
                (1 shl android.view.MotionEvent.ACTION_POINTER_INDEX_SHIFT)
            PinchGesture.Action.MOVE -> android.view.MotionEvent.ACTION_MOVE
            PinchGesture.Action.POINTER_UP -> android.view.MotionEvent.ACTION_POINTER_UP or
                (1 shl android.view.MotionEvent.ACTION_POINTER_INDEX_SHIFT)
            PinchGesture.Action.UP -> android.view.MotionEvent.ACTION_UP
        }
        val coords = e.fingers.map { p ->
            android.view.MotionEvent.PointerCoords().apply {
                x = p.x
                y = p.y
                pressure = 1f
                size = 1f
            }
        }.toTypedArray()
        return android.view.MotionEvent.obtain(
            down, at, action, coords.size, props.copyOfRange(0, coords.size), coords,
            0, 0, 1f, 1f, 0, 0, android.view.InputDevice.SOURCE_TOUCHSCREEN, 0,
        )
    }

    private fun liftAfterFailure(
        down: Long,
        last: PinchGesture.Event,
        props: Array<android.view.MotionEvent.PointerProperties>,
    ) {
        val now = android.os.SystemClock.uptimeMillis()
        val automation = instrumentation.automation
        if (last.fingers.size == 2 && last.action != PinchGesture.Action.POINTER_UP) {
            automation.injectInputEvent(
                motionEvent(down, now, PinchGesture.Event(0, PinchGesture.Action.POINTER_UP, last.fingers), props),
                true,
            )
        }
        if (last.action != PinchGesture.Action.UP) {
            automation.injectInputEvent(
                motionEvent(down, now, PinchGesture.Event(0, PinchGesture.Action.UP, listOf(last.fingers[0])), props),
                true,
            )
        }
    }

    private companion object {
        const val FRAME_MS = 16L
        // how long an ordinary tap holds the finger down: one frame
        const val PRESS_MS = FRAME_MS
        const val SWIPE_MS = 300L
    }
}
