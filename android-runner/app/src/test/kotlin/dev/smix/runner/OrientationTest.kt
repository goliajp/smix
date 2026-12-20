package dev.smix.runner

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class OrientationTest {
    private val names = listOf("portrait", "landscapeLeft", "landscapeRight", "portraitUpsideDown")

    @Test
    fun aPhoneKeepsTheRotationsMeasuredOnIt() {
        assertEquals(listOf(0, 1, 3, 2), names.map { Orientation.rotationFor(it, naturalIsLandscape = false) })
    }

    @Test
    fun aTabletCountsItsRotationsFromLandscape() {
        // portrait on a 2560x1600 tablet is a quarter turn off its
        // natural axis; rotation 0 there is landscape
        val rotations = names.map { Orientation.rotationFor(it, naturalIsLandscape = true) }
        assertEquals(listOf(3, 0, 2, 1), rotations)
        assertEquals(4, rotations.toSet().size)
    }

    @Test
    fun portraitIsNeverTheNaturalRotationOfALandscapeDisplay() {
        // the defect: "portrait" sent rotation 0 to a tablet, which is
        // landscape, and the read-back agreed with the wrong number
        val portrait = Orientation.rotationFor("portrait", naturalIsLandscape = true)!!
        assertTrue(portrait % 2 == 1)
    }

    @Test
    fun theNaturalAxisIsReadWhicheverWayTheDisplayIsTurnedNow() {
        assertTrue(Orientation.naturalIsLandscape(2560, 1600, 0))
        assertTrue(Orientation.naturalIsLandscape(1600, 2560, 3))
        assertTrue(Orientation.naturalIsLandscape(2560, 1600, 2))
        assertFalse(Orientation.naturalIsLandscape(1080, 2340, 0))
        assertFalse(Orientation.naturalIsLandscape(2340, 1080, 1))
        assertFalse(Orientation.naturalIsLandscape(1000, 1000, 0))
    }

    @Test
    fun anUnknownNameHasNoRotation() {
        assertEquals(null, Orientation.rotationFor("sideways", naturalIsLandscape = false))
        assertEquals(null, Orientation.rotationFor("landscape", naturalIsLandscape = true))
    }

    @Test
    fun onlyTheRotationUiAutomatorCannotFreezeGoesThroughSettings() {
        assertEquals(
            listOf(Orientation.Turn.NATURAL, Orientation.Turn.LEFT, Orientation.Turn.SETTINGS, Orientation.Turn.RIGHT),
            (0..3).map { Orientation.turnFor(it) },
        )
        assertEquals("settings put system user_rotation 2", Orientation.settingsCommands(2).last())
    }

    @Test
    fun theBodySaysWhetherTheRotationTook() {
        val ok = JSONObject(RunnerWire.setOrientationBody(true, "landscapeRight", 3))
        assertEquals("ok", ok.getString("status"))
        assertEquals("landscapeRight", ok.getString("orientation"))
        val not = JSONObject(RunnerWire.setOrientationBody(false, "portrait", 0))
        assertEquals(false, not.getBoolean("ok"))
        assertEquals("rotation_did_not_take", not.getString("status"))
    }

    @Test
    fun aRotationAnAppPinnedSaysWhichAppAndWhatItAskedFor() {
        // read off emulator-5554, API 36: the launcher in front, then Settings
        val launcher = "  mLastOrientationSource=WindowedMagnification:0:31@68443349\n    mLastOrientation=5\n"
        val settings = "    mLastOrientation=-1\n"
        assertEquals(5, Orientation.requestedOf(launcher))
        assertEquals(-1, Orientation.requestedOf(settings))
        assertEquals(null, Orientation.requestedOf("no such line"))
        val pinned = Orientation.didNotTakeSaw(0, 1, "com.example.app", 1)
        assertTrue(pinned, pinned.contains("com.example.app asks for a fixed orientation (portrait)"))
        val free = Orientation.didNotTakeSaw(0, 1, null, -1)
        assertTrue(free, free.contains("does not fix the orientation"))
        assertEquals(null, Orientation.fixedName(-1))
        assertEquals(null, Orientation.fixedName(4))
    }

    @Test
    fun aTurnTheDisplayDidNotKeepIsAnsweredAsNotTaken() {
        // a display that reads landscape at one look and portrait from the
        // next on, behind an app that fixes portrait
        var looks = 0
        var now = 0L
        val held = Poll.untilItStays(
            3000, 50, 500, { _ -> looks += 1; if (looks == 3) 1 else 0 }, { it == 1 }, { now }, { now += it },
        )
        assertFalse(held.stayed)
        val saw = Orientation.didNotTakeSaw(held.last, 1, "com.example.app", 1, held.left)
        assertTrue(saw, saw.startsWith("the display read rotation 1 and did not stay there: it reads 0 (asked for 1)"))
        assertTrue(saw, saw.contains("com.example.app asks for a fixed orientation (portrait)"))
        val body = JSONObject(RunnerWire.setOrientationBody(held.stayed, "landscapeLeft", held.last, saw))
        assertEquals("rotation_did_not_take", body.getString("error"))
        assertEquals(saw, body.getString("saw"))
        // a display that never read as asked keeps the earlier sentence
        val never = Orientation.didNotTakeSaw(0, 1, "com.example.app", -1, before = 0)
        assertTrue(never, never.startsWith("the display stayed at rotation 0 (asked for 1)"))
    }

    @Test
    fun aDisplayLookedAtOnceOrNotAtAllIsNotSaidToHaveStayed() {
        val once = Orientation.didNotTakeSaw(0, 1, "com.example.app", -1)
        assertTrue(once, once.startsWith("the display read rotation 0 at its only look (asked for 1)"))
        val none = Orientation.didNotTakeSaw(null, 1, "com.example.app", -1)
        assertTrue(none, none.startsWith("no look at the display's rotation finished (asked for 1)"))
    }

    @Test
    fun aDisplayStillTurningSaysWhatTheLookBeforeTheLastRead() {
        var now = 0L
        // two looks, one before the limit and one past it
        val reads = ArrayDeque(listOf(3, 0))
        val turning = Poll.untilItStays(50, 50, 500, { reads.removeFirst() }, { it == 1 }, { now }, { now += it })
        assertEquals(Poll.Held(0, stayed = false, left = 0, before = 3), turning)
        val saw = Orientation.didNotTakeSaw(turning.last, 1, "com.example.app", -1, turning.left, turning.before)
        assertTrue(saw, saw.startsWith("the display read rotation 3 at one look and 0 at the next (asked for 1)"))
        val body = JSONObject(RunnerWire.setOrientationBody(false, "landscapeLeft", turning.last, saw, turning.before))
        assertEquals(0, body.getInt("rotation"))
        assertEquals(3, body.getInt("previousRotation"))
        val once = Poll.untilItStays(0, 50, 500, { 0 }, { it == 1 }, { now }, { now += it })
        assertEquals(null, once.before)
        val alone = JSONObject(RunnerWire.setOrientationBody(false, "landscapeLeft", once.last, "saw", once.before))
        assertFalse(alone.has("previousRotation"))
    }

    @Test
    fun aRefusedTurnNamesItselfForTheHost() {
        val not = JSONObject(RunnerWire.setOrientationBody(false, "landscapeLeft", 0, "the display stayed"))
        assertEquals("rotation_did_not_take", not.getString("error"))
        assertEquals("the display stayed", not.getString("saw"))
        assertFalse(JSONObject(RunnerWire.setOrientationBody(true, "portrait", 0)).has("error"))
    }
}
