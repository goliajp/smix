// Which windows a look walks first, and when it goes on to the rest.

package dev.smix.runner

import dev.smix.runner.FocusInTarget.Place
import dev.smix.runner.FocusInTarget.Tapped
import dev.smix.runner.WalkScope.Window
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WalkScopeTest {
    private val app = Window(1, true, listOf(HitChain.Box(0, 0, 400, 800)))
    private val dialog = Window(2, true, listOf(HitChain.Box(50, 300, 350, 500)))
    private val keyboard = Window(3, false, listOf(HitChain.Box(0, 500, 400, 800)))
    private val bar = Window(4, false, listOf(HitChain.Box(0, 0, 400, 40)))
    private val all = listOf(app, dialog, keyboard, bar)

    private fun ids(ws: List<Window>) = ws.map { it.id }

    @Test
    fun the_windows_of_a_scoped_walk() {
        // application windows always; a system window only when it takes touches at the place
        assertEquals(listOf(1, 2), ids(WalkScope.windowsToWalk(all, 1, Place(200, 200))))
        assertEquals(listOf(1, 2, 4), ids(WalkScope.windowsToWalk(all, 1, Place(200, 20))))
        // the keyboard's window by the same rule, or when it holds the focus
        assertEquals(listOf(1, 2, 3), ids(WalkScope.windowsToWalk(all, 1, Place(200, 600))))
        assertEquals(listOf(1, 2, 3), ids(WalkScope.windowsToWalk(all, 3, Place(200, 200))))
        // the focused node's window of any type
        assertEquals(listOf(1, 2, 4), ids(WalkScope.windowsToWalk(all, 4, Place(200, 200))))
        // the edge a region ends at is outside it
        assertEquals(listOf(1, 2), ids(WalkScope.windowsToWalk(all, 1, Place(200, 40))))
        // no place: every window
        assertEquals(listOf(1, 2, 3, 4), ids(WalkScope.windowsToWalk(all, 1, null)))
    }

    @Test
    fun the_rest_is_each_window_left_once() {
        val scoped = WalkScope.windowsToWalk(all, 1, Place(200, 200))
        val rest = WalkScope.rest(all, scoped)
        assertEquals(listOf(3, 4), ids(rest))
        assertEquals(ids(all).sorted(), (ids(scoped) + ids(rest)).sorted())
    }

    private fun counted(t: Tapped, vararg nodes: FocusInTarget.Node): FocusInTarget.Carriers {
        val tally = FocusTally(t)
        nodes.forEach { tally.enter(it); tally.leave() }
        return tally.carriers()
    }

    private fun field(res: String?, desc: String?, top: Int) =
        FocusInTarget.nodeOf(res, desc, null, "android.widget.EditText", 0, top, 100, top + 50, true)

    @Test
    fun when_the_walk_widens() {
        val byLabel = field(null, "Email", 0)
        val byId = field("com.app:id/email", null, 100)
        val twin = field("com.app:id/email", null, 200)
        // an identifier sent, a label carrier in scope and no identifier carrier
        assertTrue(WalkScope.widens(counted(Tapped("email", "Email", null), byLabel), Tapped("email", "Email", null)))
        // no identifier sent, no label or words carrier
        assertTrue(WalkScope.widens(counted(Tapped(null, "Email", null), byId), Tapped(null, "Email", null)))
        // the host says shared and one field was counted
        val shared = Tapped("email", null, null, shared = true)
        assertTrue(WalkScope.widens(counted(shared, byId), shared))
        assertFalse(WalkScope.widens(counted(shared, byId, twin), shared))
        // no word from the host and one carrier
        assertFalse(WalkScope.widens(counted(Tapped("email", null, null), byId), Tapped("email", null, null)))
        assertFalse(WalkScope.widens(counted(Tapped(null, "Email", null), byLabel), Tapped(null, "Email", null)))
    }
}
