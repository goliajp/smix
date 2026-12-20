// What a fill's tap notes under its point, and when the focused node is
// still the noted one.

package dev.smix.runner

import dev.smix.runner.FieldNote.Position
import dev.smix.runner.FieldNote.Seen
import dev.smix.runner.FieldNote.Under
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class FieldNoteTest {
    private fun box(l: Int, t: Int, r: Int, b: Int) = HitChain.Box(l, t, r, b)

    private fun u(name: String, b: HitChain.Box, takes: Boolean, vararg kids: Under<String>) = Under(name, b, takes, kids.toList())

    @Test
    fun the_node_chosen_under_the_point() {
        // innermost: an editable wrapper over its input gives the input
        val input = u("input", box(10, 10, 90, 40), true)
        assertEquals("input", FieldNote.innermost(u("root", box(0, 0, 400, 800), false, u("search", box(0, 0, 100, 50), true, input)))?.ref)
        // two side by side, neither below the other: none
        val two = u("root", box(0, 0, 400, 800), false, u("a", box(0, 0, 100, 50), true), u("b", box(0, 0, 100, 50), true))
        assertNull(FieldNote.innermost(two))
        // none that takes text: none
        assertNull(FieldNote.innermost(u("root", box(0, 0, 400, 800), false, u("caption", box(0, 0, 100, 20), false))))
        // a window on top that takes the touch at the point hides the one below
        val below = FieldNote.Window(1, listOf(box(0, 0, 400, 800)), "app")
        val cover = FieldNote.Window(5, listOf(box(0, 0, 400, 100)), "sheet")
        assertEquals("sheet", FieldNote.topmost(listOf(below, cover), 50, 50)?.ref)
        assertEquals("app", FieldNote.topmost(listOf(below, cover), 50, 150)?.ref)
        assertNull(FieldNote.topmost(listOf(cover), 50, 150))
    }

    @Test
    fun the_hosts_box() {
        val hostBox = intArrayOf(0, 100, 100, 150)
        assertTrue(FieldNote.inHostBox(box(0, 100, 100, 150), hostBox, 3, 50, 125))
        assertTrue(FieldNote.inHostBox(box(-3, 97, 103, 153), hostBox, 3, 50, 125))
        assertFalse(FieldNote.inHostBox(box(-4, 100, 100, 150), hostBox, 3, 50, 125))
        assertFalse(FieldNote.inHostBox(box(0, 100, 100, 154), hostBox, 3, 50, 125))
        // a box of no size asks only that the node holds the point
        val point = intArrayOf(50, 125, 50, 125)
        assertTrue(FieldNote.inHostBox(box(0, 0, 400, 800), point, 3, 50, 125))
        assertFalse(FieldNote.inHostBox(box(0, 200, 400, 800), point, 3, 50, 125))
    }

    /** A window whose root's left edge is at [dx], with a scroll view holding one field whose top is at [fieldTop]. */
    private fun window(dx: Int, fieldTop: Int) = u(
        "decor", box(dx, 0, dx + 1080, 2400), false,
        u("scroll", box(dx, 183, dx + 1080, 1977), false, u("field", box(dx, fieldTop, dx + 1080, fieldTop + 118), true)),
    )

    // what the host read: the field at the top of 1741 in a window at rest at the left edge
    private val asked = FieldNote.Asked(intArrayOf(0, 1741, 1080, 1859), intArrayOf(0, 0, 1080, 2400))

    private fun note(root: Under<String>?, a: FieldNote.Asked = asked) = FieldNote.choose(root, a, 3, 540, 1800)

    @Test
    fun a_window_still_sliding_in_keeps_its_field() {
        // every frame of the window 184 px to the right, the root's too
        assertEquals(FieldNote.Noted.Kept::class, note(window(184, 1741))::class)
        assertEquals("field", (note(window(184, 1741)) as FieldNote.Noted.Kept).field.ref)
        assertEquals("field", (note(window(0, 1741)) as FieldNote.Noted.Kept).field.ref)
        // a host with no root to send is held to the screen, as before
        val noRoot = FieldNote.Asked(asked.box, null)
        assertEquals(FieldNote.Noted.Empty(FieldNote.Why.OUTSIDE), note(window(184, 1741), noRoot))
        assertEquals("field", (note(window(0, 1741), noRoot) as FieldNote.Noted.Kept).field.ref)
    }

    @Test
    fun a_field_that_moved_in_its_window_is_not_kept() {
        // the window at rest, the row 342 px higher
        assertEquals(FieldNote.Noted.Empty(FieldNote.Why.OUTSIDE), note(window(0, 1399)))
        // the window slid and the row moved
        assertEquals(FieldNote.Noted.Empty(FieldNote.Why.OUTSIDE), note(window(184, 1399)))
        // a move within the slack is the same place; one past it is not
        assertEquals(FieldNote.Noted.Kept::class, note(window(184, 1744))::class)
        assertEquals(FieldNote.Noted.Empty(FieldNote.Why.OUTSIDE), note(window(184, 1745)))
    }

    @Test
    fun a_row_scrolled_under_the_point_is_not_kept() {
        // one Compose root per row of a list, 400 px apart, each row's field
        // 141 px down its row; only the nodes over the point are listed
        fun row(name: String, top: Int) = u(name, box(0, top, 1080, top + 400), false, u("field$name", box(0, top + 141, 1080, top + 259), true))
        fun list(row: Under<String>) = u("decor", box(0, 0, 1080, 2400), false, u("list", box(0, 183, 1080, 2337), false, row))
        // the host read row A's field at the top of 1741 through the probe,
        // and sends no root for it
        val probeRead = FieldNote.Asked(intArrayOf(0, 1741, 1080, 1859), null)
        assertEquals("fieldA", (note(list(row("A", 1600)), probeRead) as FieldNote.Noted.Kept).field.ref)
        // the list scrolled 450 px, and row B's field is under the point
        assertEquals(FieldNote.Noted.Empty(FieldNote.Why.OUTSIDE), note(list(row("B", 1550)), probeRead))
    }

    @Test
    fun the_root_is_the_node_the_size_of_the_hosts() {
        // a host root below the status bar: the node of that size here is
        // the root, not the window's decor
        val compose = FieldNote.Asked(intArrayOf(0, 1741, 1080, 1859), intArrayOf(0, 132, 1080, 2337))
        fun decor(dx: Int, fieldTop: Int) = u(
            "decor", box(dx, 0, dx + 1080, 2400), false,
            u("compose", box(dx, 132, dx + 1080, 2337), false, u("field", box(dx, fieldTop, dx + 1080, fieldTop + 118), true)),
        )
        assertEquals("field", (note(decor(184, 1741), compose) as FieldNote.Noted.Kept).field.ref)
        assertEquals(FieldNote.Noted.Empty(FieldNote.Why.OUTSIDE), note(decor(184, 1609), compose))
        // nothing over the field here has the size of the host's root
        val dialog = FieldNote.Asked(intArrayOf(0, 1741, 1080, 1859), intArrayOf(40, 900, 1040, 1900))
        assertEquals(FieldNote.Noted.Empty(FieldNote.Why.NO_ROOT), note(window(184, 1741), dialog))
    }

    @Test
    fun a_window_frame_from_the_probe_finds_the_windows_root() {
        // the probe's frame of the activity's window, at rest at the left edge
        val probe = FieldNote.Asked(intArrayOf(0, 1741, 1080, 1859), intArrayOf(0, 0, 1080, 2400))
        // a Compose root below an app bar of 132: the node the size of the
        // window's frame is the decor, not the Compose view
        fun decor(dx: Int, fieldTop: Int) = u(
            "decor", box(dx, 0, dx + 1080, 2400), false,
            u("compose", box(dx, 132, dx + 1080, 2337), false, u("field", box(dx, fieldTop, dx + 1080, fieldTop + 118), true)),
        )
        assertEquals("field", (note(decor(184, 1741), probe) as FieldNote.Noted.Kept).field.ref)
        assertEquals("field", (note(decor(0, 1741), probe) as FieldNote.Noted.Kept).field.ref)
        assertEquals(FieldNote.Noted.Empty(FieldNote.Why.OUTSIDE), note(decor(184, 1609), probe))
        // a dialog's window with an origin of its own: its frame is its root's size
        val dialogFrame = FieldNote.Asked(intArrayOf(40, 1741, 1040, 1859), intArrayOf(40, 900, 1040, 1900))
        fun dialog(fieldTop: Int) = u(
            "dialog", box(40, 900, 1040, 1900), false, u("field", box(40, fieldTop, 1040, fieldTop + 118), true),
        )
        assertEquals("field", (note(dialog(1741), dialogFrame) as FieldNote.Noted.Kept).field.ref)
        assertEquals(FieldNote.Noted.Empty(FieldNote.Why.OUTSIDE), note(dialog(1641), dialogFrame))
    }

    @Test
    fun a_row_scrolled_under_the_point_is_not_kept_with_the_windows_frame() {
        // every row's probe root carries the same window frame, so the root
        // here is the window, and a different row under the point is elsewhere in it
        fun row(name: String, top: Int) = u(name, box(0, top, 1080, top + 400), false, u("field$name", box(0, top + 141, 1080, top + 259), true))
        fun list(row: Under<String>) = u("decor", box(0, 0, 1080, 2400), false, u("list", box(0, 183, 1080, 2337), false, row))
        val probe = FieldNote.Asked(intArrayOf(0, 1741, 1080, 1859), intArrayOf(0, 0, 1080, 2400))
        assertEquals("fieldA", (note(list(row("A", 1600)), probe) as FieldNote.Noted.Kept).field.ref)
        assertEquals(FieldNote.Noted.Empty(FieldNote.Why.OUTSIDE), note(list(row("B", 1550)), probe))
    }

    @Test
    fun an_empty_note_says_why() {
        assertEquals(FieldNote.Noted.Empty(FieldNote.Why.NO_WINDOW), note(null))
        assertEquals(FieldNote.Noted.Empty(FieldNote.Why.NO_FIELD), note(u("decor", box(0, 0, 1080, 2400), false)))
        assertEquals("fieldNote=31 note=empty why=outside", FieldNote.line(31, note(window(0, 1399))))
        assertEquals("fieldNote=31 note=kept", FieldNote.line(31, note(window(184, 1741))))
        assertEquals(
            listOf("noWindow", "noField", "noRoot", "outside"),
            FieldNote.Why.values().map { it.word },
        )
    }

    private val noted = Seen("com.app:id/qty", "Quantity", "android.widget.EditText", "how many", "", Position.View(3 to 0, false))

    @Test
    fun each_guard_alone_turns_the_note_off() {
        assertTrue(FieldNote.same(noted, noted.copy()))
        val off = listOf(
            noted.copy(identifier = "com.app:id/other"),
            noted.copy(label = "Amount"),
            noted.copy(className = "android.widget.AutoCompleteTextView"),
            noted.copy(hint = null),
            // a field that wrote its own text when it took the focus
            noted.copy(text = "0"),
        )
        assertEquals(5, off.size)
        off.forEach { assertFalse("$it", FieldNote.same(noted, it)) }
        // the text after the runner's own clear is what the note then holds
        val typed = noted.copy(text = "12")
        val cleared = typed.copy(text = "")
        assertFalse(FieldNote.same(typed, cleared))
        assertTrue(FieldNote.same(typed.copy(text = cleared.text), cleared))
    }

    @Test
    fun the_place_of_a_view_in_its_list() {
        fun on(at: Position, now: Position) = FieldNote.same(noted.copy(position = at), noted.copy(position = now))
        val rows = listOf(
            Triple(Position.View(3 to 0, false), Position.View(3 to 0, false), true),
            Triple(Position.View(3 to 0, false), Position.View(4 to 0, false), false),
            Triple(Position.View(0 to 3, false), Position.View(0 to 4, false), false),
            // a staggered grid: the span, and -1 for the other axis
            Triple(Position.View(-1 to 2, false), Position.View(-1 to 2, false), false),
            Triple(Position.View(2 to 0, false), Position.View(2 to -1, false), false),
            // a collection above and no item between
            Triple(Position.View(null, true), Position.View(null, true), false),
            Triple(Position.View(3 to 0, false), Position.View(null, true), false),
            // no position and no collection anywhere: a plain form in a scroll view
            Triple(Position.View(null, false), Position.View(null, false), true),
            // a Compose node is told by its own id
            Triple(Position.Compose, Position.Compose, true),
            Triple(Position.Compose, Position.View(null, false), false),
        )
        rows.forEach { (at, now, want) -> assertEquals("$at $now", want, on(at, now)) }
        assertEquals(10, rows.size)
    }

    @Test
    fun the_wire_keys_of_the_note() {
        assertEquals(RunnerWire.NormRect(0.1, 0.2, 0.3, 0.05), FieldNote.askedOf("""{"nx":0.5,"ny":0.5,"noteField":[0.1,0.2,0.3,0.05]}"""))
        assertNull(FieldNote.askedOf("""{"nx":0.5,"ny":0.5}"""))
        assertNull(FieldNote.askedOf("""{"nx":0.5,"ny":0.5,"noteField":null}"""))
        val bad = assertThrows(IllegalArgumentException::class.java) { FieldNote.askedOf("""{"nx":0.5,"ny":0.5,"noteField":[0.1,0.2]}""") }
        assertEquals("noteField must be four numbers", bad.message)
        assertEquals(RunnerWire.NormRect(0.0, 0.0, 1.0, 1.0), FieldNote.rootOf("""{"nx":0.5,"ny":0.5,"noteRoot":[0,0,1,1]}"""))
        assertNull(FieldNote.rootOf("""{"nx":0.5,"ny":0.5}"""))
        val badRoot = assertThrows(IllegalArgumentException::class.java) { FieldNote.rootOf("""{"noteRoot":[0,0,1]}""") }
        assertEquals("noteRoot must be four numbers", badRoot.message)
        assertEquals(7L, RunnerWire.decodeInputText("""{"text":"x","fieldNote":7}""").fieldNote)
        assertEquals(7L, RunnerWire.decodeClearText("""{"fieldNote":7}""").fieldNote)
        assertNull(RunnerWire.decodeClearText("{}").fieldNote)
        assertThrows(IllegalArgumentException::class.java) { RunnerWire.decodeClearText("""{"fieldNote":"7"}""") }
        val body = org.json.JSONObject(RunnerWire.tapAtNormCoordBody(true, 1080, 2400, 5, 6, HitChain.Reading.Read(HitChain.Reader.ACCESSIBILITY, emptyList(), emptyList()), 3L))
        assertEquals(3L, body.getLong("fieldNote"))
        assertFalse(org.json.JSONObject(RunnerWire.tapAtNormCoordBody(true, 1080, 2400, 5, 6, HitChain.Reading.Read(HitChain.Reader.ACCESSIBILITY, emptyList(), emptyList()))).has("fieldNote"))
    }
}
