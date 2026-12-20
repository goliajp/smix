// Is the focused field in what the host tapped? Every node here is made by
// nodeOf from the strings an accessibility node gives, as the route makes them.

package dev.smix.runner

import dev.smix.runner.FocusInTarget.Box
import dev.smix.runner.FocusInTarget.Seen
import dev.smix.runner.FocusInTarget.Sharing
import dev.smix.runner.FocusInTarget.Tapped
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class FocusInTargetTest {
    private fun node(res: String?, desc: String?, text: String?, cls: String, l: Int, t: Int, r: Int, b: Int, takes: Boolean) =
        FocusInTarget.nodeOf(res, desc, text, cls, l, t, r, b, takes)

    private fun field(res: String?, desc: String?, l: Int, t: Int, r: Int, b: Int) =
        node(res, desc, "typed so far", "android.widget.EditText", l, t, r, b, true)

    private var walks = 0

    /** Decide with [screen] as every node of every window, none under another; counts the walks. */
    private fun decide(chain: List<FocusInTarget.Node>, screen: List<FocusInTarget.Node>, t: Tapped): Seen {
        walks = 0
        return FocusInTarget.decide(chain, {
            walks++
            val tally = FocusTally(t)
            screen.forEach { tally.enter(it); tally.leave() }
            tally.carriers()
        }, t)
    }

    @Test
    fun the_table() {
        val results = mutableListOf<Pair<Any?, Any?>>()
        val calls = mutableListOf<Int>()
        fun row(want: Any?, got: Any?) = results.add(want to got)

        // (1) the host's short form against the node's full resource name
        val email = field("com.app:id/email", null, 0, 0, 100, 50)
        row(Seen.In, decide(listOf(email), listOf(email), Tapped("email", null, null))); calls += walks
        row(false, FocusInTarget.byIdentifier(email.copy(identifier = "com.app:id/email"), Tapped("email", null, null)))
        // (2) a name with no `:id/` is itself
        row(true, FocusInTarget.byIdentifier(field("email_tag", null, 0, 0, 1, 1), Tapped("email_tag", null, null)))
        // (3) a wrapper named by its description, the focused field its child
        val inner = field(null, null, 10, 10, 90, 40)
        val wrapper = node(null, "Email", null, "android.widget.LinearLayout", 0, 0, 100, 50, false)
        row(Seen.In, decide(listOf(inner, wrapper), listOf(wrapper, inner), Tapped(null, "Email", null))); calls += walks
        // (4) a wrapper that is not an ancestor, the field drawn inside it
        val root = node(null, null, null, "android.widget.FrameLayout", 0, 0, 400, 800, false)
        row(Seen.In, decide(listOf(inner, root), listOf(wrapper, inner, root), Tapped(null, "Email", null))); calls += walks
        // (5) a heading tapped that has only text; another field focused
        val heading = node(null, null, "Email", "android.widget.TextView", 0, 0, 100, 20, false)
        val other = field(null, null, 0, 100, 100, 150)
        row(Seen.Elsewhere(false), decide(listOf(other, root), listOf(heading, other, root), Tapped(null, null, "Email")))
        val holdsEmail = node(null, null, "Email", "android.widget.EditText", 0, 0, 100, 50, true)
        row(Seen.TappedNotSeen, decide(listOf(other, root), listOf(holdsEmail, other, root), Tapped(null, null, "Email")))
        // (6) a field tapped, another field focused
        val password = field(null, "Password", 0, 200, 100, 250)
        row(Seen.Elsewhere(true), decide(listOf(other, root), listOf(password, other, root), Tapped(null, "Password", null)))
        // (7) nothing on screen carries it
        row(Seen.TappedNotSeen, decide(listOf(other, root), listOf(other, root), Tapped("gone", null, null)))
        // (8) one resource name on two rows
        val row1 = field("com.app:id/row_input", null, 0, 0, 100, 50)
        val row2 = field("com.app:id/row_input", null, 0, 60, 100, 110)
        val third = field("com.app:id/notes", null, 0, 300, 100, 350)
        row(Seen.Several(2, Sharing.FIELDS), decide(listOf(row2, root), listOf(row1, row2, root), Tapped("row_input", null, null)))
        row(Seen.Several(2, Sharing.FIELDS), decide(listOf(third, root), listOf(row1, row2, third, root), Tapped("row_input", null, null)))
        // (9) the focused field has no name at all
        val title = node(null, "Title", null, "android.widget.TextView", 0, 0, 100, 20, false)
        row(Seen.Elsewhere(false), decide(listOf(other, root), listOf(title, other, root), Tapped(null, "Title", null)))
        // (10) a node from the probe: a test tag the app does not expose
        val composeHeading = node(null, null, "Email", "android.view.View", 0, 0, 100, 50, false)
        row(Seen.In, decide(listOf(inner, composeHeading), listOf(composeHeading, inner), Tapped("email_tag", null, "Email"))); calls += walks
        val bare = node(null, null, null, "android.widget.EditText", 0, 0, 100, 50, true)
        row(Seen.TappedNotSeen, decide(listOf(bare, root), listOf(bare, root), Tapped("email_tag", null, null)))
        // (11) a label beside an identifier
        row(false, FocusInTarget.byLabelOrWords(field("com.app:id/other", "Email", 0, 0, 1, 1), Tapped("email", "Email", null)))
        val labelled = field(null, "Email", 0, 0, 100, 50)
        row(Seen.In, decide(listOf(labelled, root), listOf(labelled, root), Tapped("email", "Email", null))); calls += walks
        val a = field("com.app:id/email", "Email", 0, 0, 100, 50)
        val twin = field(null, "Email", 0, 100, 100, 150)
        row(Seen.Elsewhere(true), decide(listOf(twin, root), listOf(a, twin, root), Tapped("email", "Email", null))); calls += walks
        // (12) two nulls never match
        row(false, FocusInTarget.byLabelOrWords(node(null, null, null, "android.view.View", 0, 0, 1, 1, false), Tapped(null, "Email", null)))
        // (13) the frame is x, y, width, height
        row(listOf(10, 20, 100, 50), FocusInTarget.frameOf(field(null, null, 10, 20, 110, 70)))

        assertEquals(19, results.size)
        results.forEachIndexed { i, (want, got) -> assertEquals("result $i", want, got) }
        assertEquals(listOf(1, 1, 1, 1, 1, 1), calls)
    }

    @Test
    fun the_judged_word_of_each_cell() {
        val cells = listOf(
            "in" to FocusInTarget.judgedWord(Seen.In, Box.NoBox),
            "inBox" to FocusInTarget.judgedWord(Seen.TappedNotSeen, Box.InBox),
            null to FocusInTarget.judgedWord(Seen.TappedNotSeen, Box.NoFieldInBox),
            null to FocusInTarget.judgedWord(Seen.TappedNotSeen, Box.NoBox),
            "inBox" to FocusInTarget.judgedWord(null, Box.InBox),
            null to FocusInTarget.judgedWord(null, Box.NoFieldInBox),
            null to FocusInTarget.judgedWord(null, Box.NoBox),
        )
        assertEquals(7, cells.size)
        cells.forEachIndexed { i, (want, got) -> assertEquals("cell $i", want, got) }
    }

    @Test
    fun the_focus_bound_of_each_cell() {
        val max = RouteLimits.FOCUS_SETTLE_MS
        fun thrown(raw: Any?, tapped: Boolean): String? =
            assertThrows(IllegalArgumentException::class.java) { FocusInTarget.focusBound(raw, tapped, max) }.message
        fun range(raw: Any) = "focusBoundMs must be a whole number of milliseconds from 0 to 6000, not $raw"
        val cells = listOf<Pair<Any?, Any?>>(
            null to FocusInTarget.focusBound(null, false, max),
            "focusBoundMs is required with tapped" to thrown(null, true),
            6000L to FocusInTarget.focusBound(6000, true, max),
            0L to FocusInTarget.focusBound(0, true, max),
            2500L to FocusInTarget.focusBound(2500, false, max),
            range("6000") to thrown("6000", true),
            range(1.5) to thrown(1.5, true),
            range(-1) to thrown(-1, true),
            range(6001) to thrown(6001, true),
        )
        assertEquals(9, cells.size)
        cells.forEachIndexed { i, (want, got) -> assertEquals("cell $i", want, got) }
    }

    @Test
    fun the_tapped_point_is_two_numbers_or_absent() {
        fun point(inner: String) =
            RunnerWire.decodeClearText("""{"focusBoundMs":300,"tapped":{"identifier":"qty"$inner}}""").tapped!!.point
        assertEquals(FocusInTarget.Point(0.5, 0.25), point(""","point":[0.5,0.25]"""))
        assertEquals(FocusInTarget.Point(0.0, 1.0), point(""","point":[0,1]"""))
        assertEquals(null, point(""))
        assertEquals(null, point(""","point":null"""))
        for (bad in listOf("[0.5]", "[0.5,0.5,0.5]", "\"0.5,0.5\"", "[\"0.5\",0.5]", "{}")) {
            val e = assertThrows(bad, IllegalArgumentException::class.java) { point(""","point":$bad""") }
            assertEquals("tapped.point must be two numbers", e.message)
        }
        // a place alone names nothing
        assertThrows(IllegalArgumentException::class.java) {
            RunnerWire.decodeClearText("""{"focusBoundMs":300,"tapped":{"point":[0.5,0.5]}}""")
        }
    }

    @Test
    fun the_tapped_shared_is_a_boolean_or_absent() {
        fun shared(inner: String) =
            RunnerWire.decodeInputText("""{"text":"x","focusBoundMs":300,"tapped":{"identifier":"qty"$inner}}""").tapped!!.shared
        assertEquals(true, shared(""","shared":true"""))
        assertEquals(false, shared(""","shared":false"""))
        assertEquals(false, shared(""))
        assertEquals(false, shared(""","shared":null"""))
        for (bad in listOf("1", "\"true\"", "[]")) {
            val e = assertThrows(bad, IllegalArgumentException::class.java) { shared(""","shared":$bad""") }
            assertEquals(true, e.message!!.startsWith("tapped.shared must be true or false"))
        }
    }
}
