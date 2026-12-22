// Pure transform coverage: norm→pixel projection, swipe-once geometry
// (maestro "see direction" semantics), long-press step calc, `input
// text` escaping, shell command assembly, KeyName → KEYCODE mapping.

package dev.smix.runner

import android.view.KeyEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class RunnerWireTransformTest {

    // MARK: - normToPixel

    @Test
    fun normToPixelProjectsAndClamps() {
        assertEquals(540, RunnerWire.normToPixel(0.5, 1080))
        assertEquals(0, RunnerWire.normToPixel(0.0, 1080))
        // 1.0 lands exactly on the extent → clamped inside the display.
        assertEquals(1079, RunnerWire.normToPixel(1.0, 1080))
        assertEquals(1079, RunnerWire.normToPixel(2.5, 1080))
        assertEquals(0, RunnerWire.normToPixel(-0.5, 1080))
    }

    // MARK: - swipeOnceCoords (maestro convention: direction = what to SEE)

    @Test
    fun swipeDownGesturesUp() {
        val q = RunnerWire.swipeOnceCoords("down", 1000, 2000)!!
        assertEquals(RunnerWire.SwipeQuad(500, 1400, 500, 600), q)
    }

    @Test
    fun swipeUpGesturesDown() {
        val q = RunnerWire.swipeOnceCoords("up", 1000, 2000)!!
        assertEquals(RunnerWire.SwipeQuad(500, 600, 500, 1400), q)
    }

    @Test
    fun swipeLeftGesturesRight() {
        val q = RunnerWire.swipeOnceCoords("left", 1000, 2000)!!
        assertEquals(RunnerWire.SwipeQuad(300, 1000, 700, 1000), q)
    }

    @Test
    fun swipeRightGesturesLeft() {
        val q = RunnerWire.swipeOnceCoords("right", 1000, 2000)!!
        assertEquals(RunnerWire.SwipeQuad(700, 1000, 300, 1000), q)
    }

    @Test
    fun swipeUnknownDirectionReturnsNull() {
        assertNull(RunnerWire.swipeOnceCoords("diagonal", 1000, 2000))
    }

    // MARK: - input text escaping

    @Test
    fun escapeReplacesSpacesWithPercentS() {
        assertEquals("hello%sworld", RunnerWire.escapeForInputText("hello world"))
    }

    @Test
    fun escapeDoublesBackslashesBeforeSpaceRewrite() {
        assertEquals("a\\\\b", RunnerWire.escapeForInputText("a\\b"))
        assertEquals("a\\\\%sb", RunnerWire.escapeForInputText("a\\ b"))
    }

    @Test
    fun inputTextCommandAssembles() {
        assertEquals("input text hello%sworld", RunnerWire.inputTextCommand("hello world"))
    }

    // MARK: - foreground command

    @Test
    fun foregroundCommandStartsTheActivityItIsGiven() {
        assertEquals(
            "am start --activity-single-top -n com.example.app/.SplashActivity",
            RunnerWire.foregroundCommand("com.example.app", ".SplashActivity"),
        )
    }

    // a phone entry and a TV entry, neither `.MainActivity`; the phone's
    // launcher is tried before the TV's
    @Test
    fun launcherActivityIsRelativeUnderThePackageAndFullOutsideIt() {
        assertEquals(
            ".nativeapp.tv.TvActivity",
            RunnerWire.launcherActivity("com.x", "com.x.nativeapp.tv.TvActivity"),
        )
        assertEquals("org.other.Main", RunnerWire.launcherActivity("com.x", "org.other.Main"))
        // a package whose name is a prefix of another's is not under it
        assertEquals("com.xy.Main", RunnerWire.launcherActivity("com.x", "com.xy.Main"))
        // an applicationId that differs from the namespace: the class lies
        // outside the package and keeps its full name
        assertEquals(
            "am start --activity-single-top -n " +
                "com.qualcomm.insight.cpplus/com.qualcomm.insight.nativeapp.MainActivity",
            RunnerWire.foregroundCommand(
                "com.qualcomm.insight.cpplus",
                RunnerWire.launcherActivity(
                    "com.qualcomm.insight.cpplus",
                    "com.qualcomm.insight.nativeapp.MainActivity",
                ),
            ),
        )
        assertEquals(
            listOf("android.intent.category.LAUNCHER", "android.intent.category.LEANBACK_LAUNCHER"),
            RunnerWire.LAUNCHER_CATEGORIES,
        )
    }

    // MARK: - KeyMap (literals cross-checked against the framework constants)

    @Test
    fun keyMapMatchesKeyEventConstants() {
        assertEquals(KeyEvent.KEYCODE_ENTER, KeyMap.androidKeyCode("return"))
        assertEquals(KeyEvent.KEYCODE_DEL, KeyMap.androidKeyCode("delete"))
        assertEquals(KeyEvent.KEYCODE_DEL, KeyMap.DEL)
        assertEquals(KeyEvent.KEYCODE_A, KeyMap.A)
        assertEquals(KeyEvent.META_CTRL_ON or KeyEvent.META_CTRL_LEFT_ON, KeyMap.CTRL)
        assertEquals(KeyEvent.KEYCODE_TAB, KeyMap.androidKeyCode("tab"))
        assertEquals(KeyEvent.KEYCODE_SPACE, KeyMap.androidKeyCode("space"))
        assertEquals(KeyEvent.KEYCODE_ESCAPE, KeyMap.androidKeyCode("escape"))
        assertEquals(KeyEvent.KEYCODE_DPAD_UP, KeyMap.androidKeyCode("arrowUp"))
        assertEquals(KeyEvent.KEYCODE_DPAD_DOWN, KeyMap.androidKeyCode("arrowDown"))
        assertEquals(KeyEvent.KEYCODE_DPAD_LEFT, KeyMap.androidKeyCode("arrowLeft"))
        assertEquals(KeyEvent.KEYCODE_HOME, KeyMap.androidKeyCode("home"))
        assertEquals(KeyEvent.KEYCODE_POWER, KeyMap.androidKeyCode("lock"))
        assertEquals(KeyEvent.KEYCODE_VOLUME_UP, KeyMap.androidKeyCode("volumeUp"))
        assertEquals(KeyEvent.KEYCODE_VOLUME_DOWN, KeyMap.androidKeyCode("volumeDown"))
        assertEquals(KeyEvent.KEYCODE_DPAD_RIGHT, KeyMap.androidKeyCode("arrowRight"))
    }

    @Test
    fun keyMapUnknownNameReturnsNull() {
        assertNull(KeyMap.androidKeyCode("fnord"))
    }
}
