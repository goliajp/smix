package dev.smix.runner

import org.json.JSONException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

// POST /scroll-screen: the body it reads. The handler hands the decoded
// path to the function /swipe-at-norm-coord uses; that part runs only on a
// device and is not covered here.
class ScrollScreenTest {
    // where a scroll looking each way sends the finger
    private val scrolls = listOf(
        "up" to RunnerWire.SwipeCoords(0.5, 0.3, 0.5, 0.7),
        "down" to RunnerWire.SwipeCoords(0.5, 0.7, 0.5, 0.3),
        "left" to RunnerWire.SwipeCoords(0.3, 0.5, 0.7, 0.5),
        "right" to RunnerWire.SwipeCoords(0.7, 0.5, 0.3, 0.5),
    )

    private fun body(direction: String, p: RunnerWire.SwipeCoords): String =
        """{"direction":"$direction","fromNx":${p.fromNx},"fromNy":${p.fromNy},"toNx":${p.toNx},"toNy":${p.toNy}}"""

    @Test
    fun decodeKeepsTheDirectionAndTheFourCoordinates() {
        var checked = 0
        for ((direction, path) in scrolls) {
            val req = ScrollScreen.decode(body(direction, path))
            assertEquals(ScrollScreen.Request(direction, path), req)
            assertEquals(RunnerWire.decodeSwipeAtNormCoord(body(direction, path)), req.path)
            checked += 1
        }
        assertEquals(4, checked)
        assertEquals(scrolls.map { it.first }.toSet(), ScrollScreen.DIRECTIONS)
    }

    @Test
    fun aDirectionThatIsNoneOfTheFourIsRefusedByName() {
        val e = assertThrows(IllegalArgumentException::class.java) {
            ScrollScreen.decode(body("sideways", scrolls[0].second))
        }
        assertTrue(e.message, e.message!!.contains("got 'sideways'"))
    }

    @Test
    fun noDirectionIsRefused() {
        val e = assertThrows(JSONException::class.java) {
            ScrollScreen.decode("""{"fromNx":0.5,"fromNy":0.7,"toNx":0.5,"toNy":0.3}""")
        }
        assertTrue(e.message, e.message!!.contains("direction"))
    }

    @Test
    fun aMissingCoordinateIsRefusedByName() {
        val e = assertThrows(JSONException::class.java) {
            ScrollScreen.decode("""{"direction":"down","fromNx":0.5,"fromNy":0.7,"toNx":0.5}""")
        }
        assertTrue(e.message, e.message!!.contains("toNy"))
    }
}
