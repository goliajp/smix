package dev.smix.probe

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * What the probe says about an element only an accessibility provider knows.
 *
 * Reported against a consumer's flow plot (2026-12-19): `flow-path-1` was in
 * the accessibility tree and nowhere in the probe's, which had walked child
 * Views and stopped at the plot that draws it.
 */
class VirtualNodesTest {
    /** A host at (100, 200), 400 x 1000, of which the top 300 show. */
    private val clip = Bounds(100, 200, 500, 500)

    private fun node(info: VirtualInfo, scrollX: Int = 0, scrollY: Int = 0) =
        virtualNode(info, 100 - scrollX, 200 - scrollY, clip)

    @Test
    fun `a rectangle in the parent is placed from the host's corner`() {
        val n = node(VirtualInfo(inParent = Bounds(10, 20, 60, 80)))!!
        assertEquals(Bounds(110, 220, 160, 280), n.bounds)
        assertEquals(n.bounds, n.visibleBounds)
        assertTrue(n.visible)
    }

    @Test
    fun `a rectangle only on the screen is taken as it is`() {
        val n = node(VirtualInfo(onScreen = Bounds(120, 230, 180, 260)))!!
        assertEquals(Bounds(120, 230, 180, 260), n.bounds)
        assertEquals(n.bounds, n.visibleBounds)
    }

    @Test
    fun `with both, the whole is the parent's and what shows is the screen's`() {
        val n = node(VirtualInfo(inParent = Bounds(0, 200, 50, 400), onScreen = Bounds(100, 400, 150, 480)))!!
        assertEquals(Bounds(100, 400, 150, 600), n.bounds)
        assertEquals(Bounds(100, 400, 150, 480), n.visibleBounds)
    }

    @Test
    fun `a screen rectangle outside the parent's one is the one believed`() {
        val n = node(VirtualInfo(inParent = Bounds(0, 0, 50, 50), onScreen = Bounds(300, 300, 350, 350)))!!
        assertEquals(Bounds(300, 300, 350, 350), n.bounds)
    }

    @Test
    fun `a node its provider put nowhere is not reported`() {
        assertNull(node(VirtualInfo(contentDescription = "nowhere")))
        assertNotNull(node(VirtualInfo(contentDescription = "somewhere", inParent = Bounds(0, 0, 1, 1))))
    }

    @Test
    fun `a host that scrolls its own content moves its nodes`() {
        val n = node(VirtualInfo(inParent = Bounds(0, 700, 50, 750)), scrollX = 5, scrollY = 600)!!
        assertEquals(Bounds(95, 300, 145, 350), n.bounds)
        assertEquals(Bounds(100, 300, 145, 350), n.visibleBounds)
    }

    @Test
    fun `a node inside another is placed from that one`() {
        val n = node(
            VirtualInfo(
                inParent = Bounds(10, 20, 200, 200),
                children = listOf(VirtualInfo(resourceName = "a:id/inner", inParent = Bounds(5, 5, 15, 15))),
            ),
            scrollY = 10,
        )!!
        assertEquals("inner", n.children.single().resourceId)
        assertEquals(Bounds(115, 215, 125, 225), n.children.single().bounds)
    }

    @Test
    fun `a node below the part that shows keeps its place and shows nothing`() {
        val n = node(VirtualInfo(inParent = Bounds(0, 700, 400, 760)))!!
        assertEquals(Bounds(100, 900, 500, 960), n.bounds)
        assertFalse(n.visible)
        assertEquals(n.visibleBounds.left, n.visibleBounds.right)
        assertEquals(n.visibleBounds.top, n.visibleBounds.bottom)
    }

    @Test
    fun `an id is reported short, whichever way the provider wrote it`() {
        val at = Bounds(0, 0, 10, 10)
        assertEquals("bar-1", node(VirtualInfo(resourceName = "com.example.app:id/bar-1", inParent = at))!!.resourceId)
        assertEquals("bar-1", node(VirtualInfo(resourceName = "bar-1", inParent = at))!!.resourceId)
    }

    @Test
    fun `empty strings are nothing, and no class is a plain View`() {
        val n = node(VirtualInfo("", "", "", "", "", inParent = Bounds(0, 0, 10, 10)))!!
        assertNull(n.resourceId)
        assertNull(n.contentDescription)
        assertNull(n.text)
        assertNull(n.hint)
        assertEquals("android.view.View", n.className)
    }

    @Test
    fun `what the provider says is carried, and the node takes no touch itself`() {
        val n = node(
            VirtualInfo("x:id/a", "desc", "text", "hint", "android.widget.Button", focused = true, enabled = false, inParent = Bounds(0, 0, 10, 10)),
        )!!
        assertEquals(
            listOf("a", "desc", "text", "hint", "android.widget.Button"),
            listOf(n.resourceId, n.contentDescription, n.text, n.hint, n.className),
        )
        assertTrue(n.focused)
        assertFalse(n.enabled)
        assertEquals(Touch.THROUGH, n.touch)
    }

    @Test
    fun `nothing a password node says leaves the probe as its characters`() {
        val at = Bounds(0, 0, 10, 10)
        val pin = node(VirtualInfo("a:id/pin", "pw=hunter2", "hunter2", "hunter2?", password = true, inParent = at))!!
        assertEquals(listOf("pin", "••••••••••", "•••••••", "••••••••"), listOf(pin.resourceId, pin.contentDescription, pin.text, pin.hint))
        assertFalse(listOf(pin).toWireJson().contains("hunter2"))
        assertEquals("hunter2", node(VirtualInfo(text = "hunter2", inParent = at))!!.text)
    }

    @Test
    fun `selected and checked are the provider's, and a node that cannot be checked says neither`() {
        val at = Bounds(0, 0, 10, 10)
        val plain = node(VirtualInfo(inParent = at))!!
        assertFalse(plain.selected)
        assertNull(plain.checked)
        val chosen = node(VirtualInfo(selected = true, inParent = at))!!
        assertTrue(chosen.selected)
        assertNull(chosen.checked)
        assertEquals(true, node(VirtualInfo(checked = true, inParent = at))!!.checked)
        assertEquals(false, node(VirtualInfo(checked = false, inParent = at))!!.checked)
    }

    @Test
    fun `a virtual node says on the wire that it is one, and a View does not`() {
        val bar = node(VirtualInfo(resourceName = "bar", inParent = Bounds(0, 0, 10, 10)))!!
        assertTrue(listOf(bar).toWireJson().contains("\"virtual\":true"))
        assertFalse(listOf(bar.copy(virtual = false)).toWireJson().contains("virtual"))
    }

    @Test
    fun `virtual nodes lie under the host's child Views`() {
        val bar = node(VirtualInfo(resourceName = "bar", inParent = Bounds(0, 0, 10, 10)))!!
        val view = bar.copy(resourceId = "view")
        assertEquals(listOf("bar", "view"), hostChildren(listOf(bar), listOf(view)).map { it.resourceId })
    }

    @Test
    fun `a node that stands for a child View gives way to the View`() {
        val stand = node(VirtualInfo(resourceName = "a:id/field", inParent = Bounds(0, 0, 10, 10)))!!
        val elsewhere = node(VirtualInfo(resourceName = "a:id/field", inParent = Bounds(0, 50, 10, 60)))!!
        val field = stand.copy(touch = Touch.TAKES, bounds = Bounds(102, 203, 108, 207))
        val row = stand.copy(resourceId = "row", children = listOf(field))
        assertEquals(listOf(elsewhere, row), hostChildren(listOf(stand, elsewhere), listOf(row)))
    }

    @Test
    fun `a device too old to ask says so`() {
        assertNull(virtualNodesUnread(34))
        assertTrue(virtualNodesUnread(33)!!.contains("API 33"))
    }
}
