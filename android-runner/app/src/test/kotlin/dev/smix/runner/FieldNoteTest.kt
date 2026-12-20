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
        assertEquals(7L, RunnerWire.decodeInputText("""{"text":"x","fieldNote":7}""").fieldNote)
        assertEquals(7L, RunnerWire.decodeClearText("""{"fieldNote":7}""").fieldNote)
        assertNull(RunnerWire.decodeClearText("{}").fieldNote)
        assertThrows(IllegalArgumentException::class.java) { RunnerWire.decodeClearText("""{"fieldNote":"7"}""") }
        val body = org.json.JSONObject(RunnerWire.tapAtNormCoordBody(true, 1080, 2400, 5, 6, HitChain.Reading.Read(HitChain.Reader.ACCESSIBILITY, emptyList(), emptyList()), 3L))
        assertEquals(3L, body.getLong("fieldNote"))
        assertFalse(org.json.JSONObject(RunnerWire.tapAtNormCoordBody(true, 1080, 2400, 5, 6, HitChain.Reading.Read(HitChain.Reader.ACCESSIBILITY, emptyList(), emptyList()))).has("fieldNote"))
    }
}
