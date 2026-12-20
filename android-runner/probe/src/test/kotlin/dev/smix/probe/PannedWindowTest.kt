package dev.smix.probe

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A window the keyboard has panned up.
 *
 * Measured on the fixture's plain View screen with the keyboard up and
 * `adjustPan`: the content moved up by 81 and every View's visible height
 * came back 81 short — the field 118 high as 37, a button 126 high as 45 —
 * and the result label, 51 high at y 846..897 with the keyboard from 1517,
 * as showing nowhere, so a find by its id had no candidates.
 *
 * The window here is the activity's, 1080x2340 at the screen's origin.
 * Its root is drawn 81 higher: `getLocationOnScreen` and
 * `getLocationInWindow` both say y=-81 for it. `getGlobalVisibleRect`
 * answers in the root's coordinates before the pan, so a View drawn at y on
 * the screen has its visible rectangle at y+81.
 */
class PannedWindowTest {
    private val pan = 81
    private val panned = windowPlace(0, -pan, 0, -pan, 1080, 2340)

    private fun view(layout: Bounds, visibleInRoot: Bounds?) = interopNode(
        resourceId = "v",
        contentDescription = null,
        text = null,
        hint = null,
        className = "android.widget.TextView",
        layout = layout,
        clip = viewClipOnScreen(layout, visibleInRoot, panned),
        placed = true,
        focused = false,
        enabled = true,
        children = emptyList(),
    )!!

    private fun Bounds.unpanned() = Bounds(left, top + pan, right, bottom + pan)

    private fun height(b: Bounds) = b.bottom - b.top

    @Test
    fun `a field keeps its whole height under the pan`() {
        val layout = Bounds(44, 700, 1036, 818)
        val n = view(layout, layout.unpanned())
        assertEquals(118, height(n.visibleBounds))
        assertEquals(layout, n.visibleBounds)
    }

    @Test
    fun `a button keeps its whole height under the pan`() {
        val layout = Bounds(44, 1200, 1036, 1326)
        assertEquals(126, height(view(layout, layout.unpanned()).visibleBounds))
    }

    @Test
    fun `a label shorter than the pan still shows`() {
        val layout = Bounds(44, 846, 1036, 897)
        val n = view(layout, layout.unpanned())
        assertTrue("the result label was reported as showing nowhere", n.visible)
        assertEquals(51, height(n.visibleBounds))
    }

    @Test
    fun `what the pan pushed above the window is cut`() {
        // Inside the root, so `getGlobalVisibleRect` says it shows; drawn
        // above the window, so nothing of it is on the screen.
        val layout = Bounds(44, -81, 1036, -11)
        val n = view(layout, layout.unpanned())
        assertFalse("a View drawn above its window was reported as showing", n.visible)
        assertEquals(0, height(n.visibleBounds))
    }

    @Test
    fun `a View the pan pushed half out of the window keeps the half inside`() {
        val layout = Bounds(44, -40, 1036, 30)
        assertEquals(Bounds(44, 0, 1036, 30), view(layout, layout.unpanned()).visibleBounds)
    }

    @Test
    fun `a window below the status bar cuts at its own top`() {
        // A window at y=64 panned by 81: its root is drawn at y=-17.
        val place = windowPlace(0, 64 - pan, 0, -pan, 1080, 2276)
        val layout = Bounds(44, 13, 1036, 113)
        val clip = viewClipOnScreen(layout, Bounds(44, 30, 1036, 130), place)
        assertEquals(Bounds(44, 64, 1036, 113), intersect(layout, clip))
    }

    @Test
    fun `the window is where it was before the pan`() {
        assertEquals(Bounds(0, 0, 1080, 2340), panned.window)
        assertEquals(-pan, panned.rootTop)
    }

    @Test
    fun `a panned window paints only inside itself`() {
        assertEquals(Bounds(0, 0, 1080, 2340 - pan), panned.rootFace())
    }

    @Test
    fun `a window with no pan paints its whole root`() {
        assertEquals(Bounds(27, 980, 1053, 1360), windowPlace(27, 980, 0, 0, 1026, 380).rootFace())
    }

    @Test
    fun `a Compose node keeps its height under the pan`() {
        // Compose's window coordinates already carry the pan.
        val layout = Bounds(44, 846, 1036, 897)
        assertEquals(layout, visibleScreenRect(layout, layout, Bounds(0, 0, 1080, 2340)))
    }

    @Test
    fun `a Compose node the pan pushed above the window is cut`() {
        // `boundsInWindow` clips to the Compose root, which the pan has
        // moved partly above the window.
        val layout = Bounds(44, -60, 1036, -10)
        val r = visibleScreenRect(layout, layout, Bounds(0, 0, 1080, 2340))
        assertEquals(0, height(r))
    }
}
