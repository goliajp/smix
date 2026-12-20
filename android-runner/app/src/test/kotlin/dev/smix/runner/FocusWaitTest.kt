// The looks of one request's wait for the focus, on a stand-in clock: how
// many of them walk the windows, and when a focus that came after a tap that
// reached no field is refused before the bound.

package dev.smix.runner

import dev.smix.runner.FocusInTarget.Next
import dev.smix.runner.FocusInTarget.Place
import dev.smix.runner.FocusInTarget.Tapped
import dev.smix.runner.FocusLook.Note
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
        note: Note<El>? = null,
        box: IntArray? = null,
    ): Waited {
        var now = 0L
        var looks = 0
        val s = Screen(screenAt(0))
        val req = FocusLook.Request(t, place, box, null, note)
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

    // A tap that reached no field: the wrapper's caption was under the point.
    private val focusedBefore = field("com.app:id/name", null, 600, 650)
    private val input = field(null, null, 120, 160)
    private val wrapper = view(null, "Email", null, 100, 200, input)
    private val other = field("com.app:id/notes", null, 400, 450)
    private val emailTap = Tapped(null, "Email", null)
    private val caption = Place(50, 105)
    private val wrapperBox = intArrayOf(0, 100, 100, 200)
    private fun screen(): List<El> = listOf(root(wrapper, other, focusedBefore))

    private fun afterTap(boundMs: Long, focusAt: (Long) -> El?, note: Note<El>? = Note.NoField(focusedBefore)) =
        wait(boundMs, emailTap, caption, focusAt, { screen() }, note, wrapperBox)

    @Test
    fun a_focus_that_came_after_the_tap_elsewhere_and_stayed_is_refused_at_the_second_look() {
        val w = afterTap(6_000, { other })
        val refused = w.next as Next.Refuse
        assertTrue(refused.elsewhere.arrivedAfterTap)
        assertEquals(2, w.looks)
        assertEquals(50, w.waitedMs)
        val body = JSONObject(AfterFocus.refusal(refused).body)
        assertEquals("focus_not_in_target", body.getString("error"))
        assertEquals("afterTap", body.getString("focusArrived"))
        assertTrue(body.getString("saw"), body.getString("saw").endsWith("; the tap reached no field, and the focus came to this one after it"))
    }

    @Test
    fun the_focus_where_it_was_before_the_tap_waits_and_the_wrapper_input_is_taken() {
        // (a) the field focused before the tap keeps the focus, the app focuses the wrapper's input at 300 ms
        val a = afterTap(6_000, { if (it >= 300) input else focusedBefore })
        assertEquals(Next.GoOn(input, "in"), a.next)
        assertEquals(7, a.looks)
        // (b) the focus passes through another field for one look first
        val b = afterTap(6_000, { if (it >= 300) input else if (it >= 250) other else focusedBefore })
        assertEquals(Next.GoOn(input, "in"), b.next)
        // still where it was before the tap until the bound: refused at the bound, never early
        val still = afterTap(450, { focusedBefore })
        val refused = still.next as Next.Refuse
        assertFalse(refused.elsewhere.arrivedAfterTap)
        assertEquals(10, still.looks)
    }

    @Test
    fun what_is_never_answered_early() {
        // no note asked for
        assertEquals(10, afterTap(450, { other }, note = null).looks)
        // a field noted under the tap
        assertEquals(10, afterTap(450, { other }, note = Note.Field(input)).looks)
        // a node at the place (the swap: a field came to where the button was)
        val atPlace = field(null, null, 100, 110)
        val swap = wait(450, emailTap, caption, { atPlace }, { listOf(root(view(null, "Email", null, 300, 350), atPlace)) }, Note.NoField(focusedBefore), intArrayOf(0, 300, 100, 350))
        assertFalse((swap.next as? Next.Refuse)?.elsewhere?.arrivedAfterTap == true)
        // bounds that changed between the two looks
        val sliding = { t: Long -> field("com.app:id/notes", null, 400 + t.toInt(), 450 + t.toInt(), key = "notes") }
        val slid = wait(450, emailTap, caption, sliding, { listOf(root(wrapper, sliding(it), focusedBefore)) }, Note.NoField(focusedBefore), wrapperBox)
        assertFalse((slid.next as Next.Refuse).elsewhere.arrivedAfterTap)
        assertEquals(10, slid.looks)
    }
}
