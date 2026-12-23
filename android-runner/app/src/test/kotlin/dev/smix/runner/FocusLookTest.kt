// Which looks for the focus walk the windows, and that a look that makes no
// walk keeps exactly the node a walk would keep. Each screen is a tree of
// nodes, walked and counted by the functions the route uses.

package dev.smix.runner

import dev.smix.runner.FocusInTarget.Next
import dev.smix.runner.FocusInTarget.Place
import dev.smix.runner.FocusInTarget.Tapped
import dev.smix.runner.FocusLook.Why
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Equal when the node is, as two reads of one accessibility node are; [key]
 * stands for the node's identity when it moves.
 */
internal class El(val node: FocusInTarget.Node, vararg val kids: El, val key: Any = node) {
    override fun equals(other: Any?) = other is El && other.key == key
    override fun hashCode() = key.hashCode()
    override fun toString() = "El(${node.identifier ?: node.label ?: node.text ?: node.type} ${node.top}..${node.bottom})"
}

internal fun field(res: String?, desc: String?, top: Int, bottom: Int, vararg kids: El, left: Int = 0, right: Int = 100, key: Any? = null): El {
    val node = FocusInTarget.nodeOf(res, desc, "typed so far", "android.widget.EditText", left, top, right, bottom, true)
    return El(node, *kids, key = key ?: node)
}

internal fun view(res: String?, desc: String?, text: String?, top: Int, bottom: Int, vararg kids: El) =
    El(FocusInTarget.nodeOf(res, desc, text, "android.view.View", 0, top, 100, bottom, false), *kids)

internal fun root(vararg kids: El) = view(null, null, null, 0, 800, *kids)

/** What the route reads of [windows], counting the walks and the boxes asked for. */
internal class Screen(var windows: List<El>, val noted: (El) -> Boolean = { true }) {
    var walks = 0
    var boxes = 0

    private fun pathTo(at: El, want: El): List<El>? {
        if (at == want) return listOf(at)
        return at.kids.firstNotNullOfOrNull { pathTo(it, want) }?.let { it + at }
    }

    fun walk(t: Tapped): FocusInTarget.Carriers {
        val tally = FocusTally(t)
        fun visit(e: El) {
            tally.enter(e.node)
            e.kids.forEach(::visit)
            tally.leave()
        }
        windows.forEach(::visit)
        return tally.carriers()
    }

    val reads = FocusLook.Reads<El>(
        node = { it.node },
        chain = { e, t ->
            val path = windows.firstNotNullOf { pathTo(it, e) }.map { it.node }
            // the route stops at the first node that carries the name
            val stop = path.indexOfFirst { n -> FocusLook.chainCarries(listOf(n), t) }
            if (stop < 0) path else path.take(stop + 1)
        },
        carriers = { walks++; walk(it) },
        box = { boxes++; FocusInTarget.Box.NoFieldInBox },
        noted = { noted(it) },
    )
}

class FocusLookTest {
    private fun place(y: Int) = Place(50, y)

    private fun look(
        s: Screen,
        focused: El?,
        t: Tapped?,
        place: Place?,
        memory: FocusLook.Memory<El> = FocusLook.Memory(),
        leftMs: Long = 1_000,
        accepted: Next.GoOn<El>? = null,
        note: El? = null,
        box: IntArray? = null,
    ): FocusLook.Looked<El> = FocusLook.look(focused, leftMs, FocusLook.Request(t, place, box, accepted, note), memory, s.reads)

    @Test
    fun each_row_of_the_table_and_the_walks_it_makes() {
        val a = field("com.app:id/qty", null, 100, 150)
        val b = field("com.app:id/qty", null, 200, 250)
        val bare = field(null, null, 300, 350)
        val s = Screen(listOf(root(a, b, bare)))
        val qty = Tapped("qty", null, null)
        val walks = mutableListOf<Int>()
        val whys = mutableListOf<Why>()
        fun row(l: FocusLook.Looked<El>) {
            walks += s.walks
            whys += l.why
            s.walks = 0
        }
        // 1 no focused node
        row(look(s, null, qty, place(125)).also { assertEquals("noFocusSeen", FocusLook.word(it.look)) })
        // 2 the accepted node
        row(look(s, a, qty, place(700), accepted = Next.GoOn(a, "inBox")).also { assertEquals("inBox", it.look.judged) })
        // 3 the request names nothing: the box decides
        row(look(s, a, null, place(700)).also { assertNull(it.look.node) })
        // 4 the chain carries and the node holds the place
        row(look(s, a, qty, place(125)).also { assertEquals("in", it.look.judged) })
        // 5 the same node, bounds and chain as the last refused look
        val memory = FocusLook.Memory<El>()
        val first = look(s, b, qty, place(125), memory)
        assertNull(first.look.node)
        s.walks = 0
        row(look(s, b, qty, place(125), memory).also { assertEquals(first.look, it.look) })
        // 6 the chain carries and the place is not held
        row(look(s, b, qty, place(125)).also { assertNull(it.look.node) })
        // 7 the chain does not carry
        row(look(s, bare, qty, place(325)).also { assertEquals("inBox", it.look.judged) })
        assertEquals(listOf(0, 0, 0, 0, 0, 1, 1), walks)
        assertEquals(listOf(Why.WALK, Why.AGAIN, Why.WALK, Why.PLACE, Why.SAME, Why.WALK, Why.WALK), whys)
    }

    @Test
    fun the_place_rule_says_in_box_for_a_shared_name_and_holds_by_its_edges() {
        val a = field("com.app:id/email", null, 100, 150)
        val s = Screen(listOf(root(a)))
        val t = Tapped("email", null, null)
        assertEquals("in", look(s, a, t, place(150)).look.judged)
        assertEquals("inBox", look(s, a, t.copy(shared = true), place(100)).look.judged)
        assertEquals(0, s.walks)
        // one pixel outside walks
        val outside = look(s, a, t, place(151))
        assertEquals(Why.WALK, outside.why)
        assertEquals(1, s.walks)
        assertEquals("in", outside.look.judged)
        s.walks = 0
        assertEquals(Why.WALK, look(s, a, t, Place(101, 125)).why)
        assertEquals(1, s.walks)
    }

    @Test
    fun an_identifier_sent_and_a_chain_that_carries_only_the_label_walks() {
        val labelled = field(null, "Email", 100, 150)
        val s = Screen(listOf(root(labelled)))
        val l = look(s, labelled, Tapped("email", "Email", null), place(125))
        assertEquals(Why.WALK, l.why)
        assertEquals(1, s.walks)
        assertEquals("in", l.look.judged)
    }

    /**
     * Every row where the chain carries the name and the node holds the
     * place: the look without a walk keeps the node exactly where the walk
     * keeps it.
     */
    @Test
    fun a_look_without_a_walk_keeps_what_the_walk_keeps() {
        val email = field("com.app:id/email", null, 0, 50)
        val inner = field(null, null, 10, 40)
        val wrapper = view(null, "Email", null, 0, 50, inner)
        val labelled = field(null, "Email", 0, 50)
        val twinA = field("com.app:id/qty", null, 100, 150)
        val twinB = field("com.app:id/qty", null, 200, 250)
        val form = view("com.app:id/form", null, null, 90, 260, field(null, null, 100, 150), field(null, null, 200, 250))
        val rows = listOf(
            Triple(listOf(root(email)), email, Tapped("email", null, null)),
            Triple(listOf(root(wrapper)), inner, Tapped(null, "Email", null)),
            Triple(listOf(root(labelled)), labelled, Tapped(null, "Email", null)),
            Triple(listOf(root(twinA, twinB)), twinB, Tapped("qty", null, null)),
            Triple(listOf(root(twinA, twinB)), twinB, Tapped("qty", null, null, shared = true)),
            Triple(listOf(root(form)), form.kids[1], Tapped("form", null, null, shared = true)),
        )
        var walked = 0
        for ((windows, focused, t) in rows) {
            val s = Screen(windows)
            val chain = s.reads.chain(focused, t)
            if (!FocusLook.chainCarries(chain, t)) continue
            val at = focused.node
            val p = Place((at.left + at.right) / 2, (at.top + at.bottom) / 2)
            val seen = FocusInTarget.decide(chain, { s.walk(t) }, t)
            val withWalk = FocusInTarget.lookAt(focused, at, seen, p) { error("box") }
            val without = look(s, focused, t, p)
            assertEquals("$focused $t", 0, s.walks)
            assertEquals("$focused $t", withWalk.node, without.look.node)
            assertNotNull("$focused $t", without.look.node)
            if (seen is FocusInTarget.Seen.Several) assertEquals("inBox", withWalk.judged)
            walked++
        }
        assertEquals(rows.size, walked)
    }

    @Test
    fun the_noted_field_is_kept_wherever_it_moved() {
        val panned = field("com.app:id/email", null, 400, 450)
        val bare = field(null, null, 500, 550)
        val twin = field("com.app:id/email", null, 600, 650)
        val s = Screen(listOf(root(panned, bare)))
        val t = Tapped("email", null, null, shared = false)
        // the place was where the field stood at the tap
        val p = place(125)
        assertEquals("in", look(s, panned, t, p, note = panned).look.judged)
        assertEquals("inBox", look(s, panned, t.copy(shared = true), p, note = panned).look.judged)
        assertEquals("inBox", look(s, bare, null, p, note = bare).look.judged)
        assertEquals(Why.NOTE, look(s, bare, null, p, note = bare).why)
        assertEquals(0, s.walks)
        // a chain that does not carry the name: the note decides nothing
        val nameless = look(s, bare, t, p, note = bare)
        assertEquals(1, s.walks)
        assertEquals(Why.WALK, nameless.why)
        assertNull(nameless.look.node)
        // a node that fails a guard is judged as without a note
        s.walks = 0
        val failed = Screen(listOf(root(panned, twin)), noted = { false })
        assertEquals(look(failed, panned, t, p).look, look(failed, panned, t, p, note = panned).look)
    }

    /**
     * A noted field that still holds the place of the tap is kept by the
     * place, with the word the note would give, and the note's reads are
     * never made; one that moved is kept by the note.
     */
    @Test
    fun a_noted_field_that_stays_put_is_kept_by_the_place_and_never_reads_the_note() {
        val email = field("com.app:id/email", null, 100, 150)
        val inner = field(null, null, 110, 140)
        val wrapper = view(null, "Email", null, 100, 150, inner)
        val bare = field(null, null, 300, 350)
        val windows = listOf(root(email, wrapper, bare))
        val byId = Tapped("email", null, null)
        val byLabel = Tapped(null, "Email", null)
        // focused, tapped, place, word, why
        val rows = listOf(
            listOf(email, byId, place(125), "in", Why.PLACE),
            listOf(email, byId.copy(shared = true), place(125), "inBox", Why.PLACE),
            listOf(inner, byLabel, place(125), "in", Why.PLACE),
            listOf(email, byId, place(700), "in", Why.NOTE),
            listOf(email, byId.copy(shared = true), place(700), "inBox", Why.NOTE),
            listOf(bare, null, place(700), "inBox", Why.NOTE),
        )
        var reads = 0
        val s = Screen(windows, noted = { reads++; true })
        for ((focused, t, p, word, why) in rows) {
            focused as El
            reads = 0
            val l = look(s, focused, t as Tapped?, p as Place, note = focused)
            assertEquals("$focused $t $p", word, l.look.judged)
            assertEquals("$focused $t $p", why, l.why)
            assertEquals("$focused $t $p", if (why == Why.PLACE) 0 else 1, reads)
            // the place rule's answer is the one a look with no note gives
            if (why == Why.PLACE) assertEquals("$focused $t $p", look(Screen(windows), focused, t, p).look, l.look)
        }
        assertEquals(0, s.walks)
    }

    @Test
    fun a_focused_node_that_is_not_the_noted_one_is_judged_as_without_a_note() {
        val a = field("com.app:id/qty", null, 100, 150)
        val b = field("com.app:id/qty", null, 200, 250)
        val bare = field(null, null, 300, 350)
        val wrapper = view(null, "Email", null, 400, 500, field(null, null, 410, 440))
        val windows = listOf(root(a, b, bare, wrapper))
        val noteOn = field(null, null, 700, 750)
        val cases = listOf(
            Triple(a, Tapped("qty", null, null), place(125)),
            Triple(b, Tapped("qty", null, null), place(125)),
            Triple(b, Tapped("qty", null, null, shared = true), place(225)),
            Triple(bare, Tapped("qty", null, null), place(325)),
            Triple(wrapper.kids[0], Tapped(null, "Email", null), place(480)),
            Triple(bare, null, place(325)),
            Triple(a, Tapped("qty", null, null), null),
        )
        var compared = 0
        for ((focused, t, p) in cases) {
            val plain = Screen(windows)
            val noted = Screen(windows)
            val without = look(plain, focused, t, p)
            val with = look(noted, focused, t, p, note = noteOn)
            assertEquals("$focused $t", without, with)
            assertEquals("$focused $t", plain.walks, noted.walks)
            compared++
        }
        assertEquals(cases.size, compared)
    }

    @Test
    fun the_line_says_why_for_each_way_a_look_answers() {
        val kept = FocusInTarget.Look("f", "in", null)
        val lines = Why.values().map { FocusLook.line(4, null, null, kept, it) }
        assertEquals(
            listOf(
                "smix-runner: fill-focus-look ms=4 walkMs=- seen=in count=- why=-",
                "smix-runner: fill-focus-look ms=4 walkMs=- seen=in count=- why=place",
                "smix-runner: fill-focus-look ms=4 walkMs=- seen=in count=- why=again",
                "smix-runner: fill-focus-look ms=4 walkMs=- seen=in count=- why=same",
                "smix-runner: fill-focus-look ms=4 walkMs=- seen=in count=- why=note",
            ),
            lines,
        )
        assertTrue(FocusLook.line(9, 3, Screen(listOf(root())).walk(Tapped("x", null, null)), kept).endsWith("count=full why=-"))
    }
}
