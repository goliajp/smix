package dev.smix.probe

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Each root says the frame of the window it is drawn in, so the host can
 * measure a field from the window and not from a root that is one row of a
 * list or sits below an app bar.
 */
class WindowFrameTest {
    private fun root(id: Int, bounds: Bounds, window: Bounds? = null) = ProbeNode(
        id = id, testTag = null, resourceId = null, text = null, hint = null,
        editableText = null, inputText = null, contentDescription = null, role = null,
        className = null, bounds = bounds, visibleBounds = bounds, focused = false,
        enabled = true, visible = true, actions = emptyList(), children = emptyList(),
        window = window,
    )

    @Test
    fun `a root writes its window's frame and no other node does`() {
        // a Compose root below an app bar of 132, in a window at rest at the origin
        val json = listOf(root(1, Bounds(0, 132, 1080, 2337), Bounds(0, 0, 1080, 2400))).toWireJson()
        assertTrue(json, json.contains("\"bounds\":[0,132,1080,2337]"))
        assertTrue(json, json.contains("\"windowFrame\":[0,0,1080,2400]"))
        assertFalse(listOf(root(1, Bounds(0, 0, 10, 10))).toWireJson().contains("windowFrame"))
    }

    @Test
    fun `a dialog's frame has its window's origin`() {
        // the dialog's root View drawn at (40, 900), at the origin of its window
        val place = windowPlace(40, 900, 0, 0, 1000, 1000)
        assertEquals(Bounds(40, 900, 1040, 1900), place.window)
    }

    @Test
    fun `a panned window's frame moves with the pan as its nodes do`() {
        // the keyboard has panned the activity's window up by 81; the
        // field's bounds, read through the probe, carry the pan
        val pan = 81
        val place = windowPlace(0, -pan, 0, -pan, 1080, 2340)
        val frame = place.drawnFrame()
        assertEquals(place.window.top - pan, frame.top)
        assertEquals(Bounds(0, -pan, 1080, 2340 - pan), frame)
        // the field at 1400..1518 in its window, drawn 81 higher
        val field = Bounds(44, 1400 - pan, 1036, 1518 - pan)
        assertEquals(1400, field.top - frame.top)
        assertEquals(1518, field.bottom - frame.top)
        // without a pan the frame is the window
        val rest = windowPlace(0, 0, 0, 0, 1080, 2340)
        assertEquals(rest.window, rest.drawnFrame())
    }

    @Test
    fun `a window's place is read once for all of its roots`() {
        // three rows of one list, each its own root, and a dialog
        val roots = listOf("app" to 1, "app" to 2, "app" to 3, "dialog" to 4)
        val reads = mutableListOf<String>()
        val placed = placedOncePerWindow(roots) { w ->
            reads.add(w)
            if (w == "app") windowPlace(0, 0, 0, 0, 1080, 2400) else windowPlace(40, 900, 0, 0, 1000, 1000)
        }
        assertEquals(listOf("app", "dialog"), reads)
        assertEquals(listOf(1, 2, 3, 4), placed.map { it.third })
        // every row carries the same frame: the window's
        assertEquals(List(3) { Bounds(0, 0, 1080, 2400) }, placed.take(3).map { it.second.window })
        assertEquals(Bounds(40, 900, 1040, 1900), placed[3].second.window)
    }
}
