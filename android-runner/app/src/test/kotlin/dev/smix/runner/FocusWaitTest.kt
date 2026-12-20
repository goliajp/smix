// The looks of one request's wait for the focus, on a stand-in clock: how
// many of them walk the windows, and that a tap that reached no field waits
// for the focus as long as any other.

package dev.smix.runner

import dev.smix.runner.FocusInTarget.Next
import dev.smix.runner.FocusInTarget.Place
import dev.smix.runner.FocusInTarget.Tapped
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class FocusWaitTest {
    private class Waited(val next: Next<El>, val looks: Int, val walks: Int, val waitedMs: Long)

    /**
     * Waits [boundMs] with [focusAt] giving the focused node at each time,
     * and [screenAt] the windows; looks are 50 ms apart and take no time.
     */
    private fun wait(
        boundMs: Long,
        t: Tapped?,
        place: Place?,
        focusAt: (Long) -> El?,
        screenAt: (Long) -> List<El>,
        noted: El? = null,
        box: IntArray? = null,
    ): Waited {
        var now = 0L
        var looks = 0
        val s = Screen(screenAt(0))
        val req = FocusLook.Request(t, place, box, null, noted)
        val memory = FocusLook.Memory<El>()
        val w = FocusInTarget.waitFocus(boundMs, { left ->
            looks++
            s.windows = screenAt(now)
            FocusLook.look(focusAt(now), left, req, memory, s.reads).look
        }, { now }, { now += it })
        return Waited(FocusInTarget.next(w), looks, s.walks, w.waitedMs)
    }

    private val a = field("com.app:id/qty", null, 100, 150)
    private val b = field("com.app:id/qty", null, 200, 250, key = "b")
    private val qty = Tapped("qty", null, null)

    @Test
    fun a_refusal_repeated_walks_at_the_first_look_and_at_the_bound() {
        val w = wait(450, qty, Place(50, 125), { b }, { listOf(root(a, b)) })
        assertTrue(w.next is Next.Refuse)
        assertEquals(10, w.looks)
        assertEquals(2, w.walks)
    }

    @Test
    fun bounds_that_change_or_another_node_walk_once_more_each() {
        val moved = field("com.app:id/qty", null, 210, 260, key = "b")
        val c = field("com.app:id/qty", null, 300, 350)
        val shifted = wait(450, qty, Place(50, 125), { if (it >= 200) moved else b }, { listOf(root(a, b, c)) })
        assertEquals(3, shifted.walks)
        val other = wait(450, qty, Place(50, 125), { if (it >= 200) c else b }, { listOf(root(a, b, c)) })
        assertEquals(3, other.walks)
    }

    @Test
    fun a_node_that_comes_to_hold_the_place_is_kept_with_no_further_walk() {
        val here = field("com.app:id/qty", null, 100, 150, left = 0, right = 100, key = "here")
        val away = field("com.app:id/qty", null, 100, 150, left = 200, right = 300, key = "here")
        // the same node, a twin beside it; it comes under the place at the third look
        val w = wait(6_000, qty, Place(50, 125), { if (it >= 100) here else away }, { listOf(root(if (it >= 100) here else away, b)) })
        assertEquals(Next.GoOn(here, "in"), w.next)
        assertEquals(3, w.looks)
        assertEquals(1, w.walks)
    }

    @Test
    fun a_bound_of_zero_is_one_look_and_one_walk() {
        val w = wait(0, qty, Place(50, 125), { b }, { listOf(root(a, b)) })
        assertEquals(1, w.looks)
        assertEquals(1, w.walks)
        assertTrue(w.next is Next.Refuse)
    }

    // A tap that reached no field: the wrapper's caption was under the point,
    // and the app focuses the wrapper's input once its animation ends.
    private val before = field("com.app:id/name", null, 600, 650)
    private val input = field(null, null, 120, 160)
    private val wrapper = view(null, "Email", null, 100, 200, input)
    private val other = field("com.app:id/notes", null, 400, 450)
    private val emailTap = Tapped(null, "Email", null)
    private val caption = Place(50, 105)
    private val wrapperBox = intArrayOf(0, 100, 100, 200)

    private fun afterTap(focusAt: (Long) -> El?) =
        wait(6_000, emailTap, caption, focusAt, { listOf(root(wrapper, other, before)) }, null, wrapperBox)

    @Test
    fun the_focus_where_it_was_before_the_tap_waits_and_the_wrapper_input_is_taken() {
        val w = afterTap { if (it >= 300) input else before }
        assertEquals(Next.GoOn(input, "in"), w.next)
        assertEquals(7, w.looks)
    }

    @Test
    fun the_focus_in_another_field_for_several_looks_waits_and_the_wrapper_input_is_taken() {
        val w = afterTap { if (it >= 300) input else if (it >= 100) other else before }
        assertEquals(Next.GoOn(input, "in"), w.next)
        assertEquals(7, w.looks)
    }
}
