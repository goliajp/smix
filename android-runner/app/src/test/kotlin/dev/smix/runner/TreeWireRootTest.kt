package dev.smix.runner

import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/// The window root says how many windows were not read, and how many of
/// those were the app's kind: the host judges an absence only on a tree
/// that read the app.
class TreeWireRootTest {
    // AccessibilityWindowInfo: application 1, input method 2, system 3
    @Test
    fun onlyApplicationWindowsCountAsTheApps() {
        assertEquals(TreeWire.Unreadable(0, 0), TreeWire.unreadableKinds(emptyList()))
        assertEquals(TreeWire.Unreadable(2, 0), TreeWire.unreadableKinds(listOf(3, 2)))
        assertEquals(TreeWire.Unreadable(3, 2), TreeWire.unreadableKinds(listOf(1, 3, 1)))
    }

    @Test
    fun theRootCarriesBothCounters() {
        for (types in listOf(emptyList(), listOf(3), listOf(1, 3), listOf(1, 1))) {
            val root = TreeWire.windowRootJson(1080, 2400, JSONArray(), TreeWire.unreadableKinds(types))
            val all = root.getInt("unreadableWindows")
            val application = root.getInt("unreadableApplicationWindows")
            assertEquals(types.size, all)
            assertEquals(types.count { it == 1 }, application)
            assertTrue("$application of $all", application <= all)
        }
    }

    @Test
    fun aRootWithNothingUnreadSaysZeroForBoth() {
        val root = TreeWire.windowRootJson(1080, 2400, JSONArray())
        assertEquals(0, root.getInt("unreadableWindows"))
        assertEquals(0, root.getInt("unreadableApplicationWindows"))
    }
}
