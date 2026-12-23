// A name that two fields go by decides nothing: the place of the tap does.
// Each screen here is a tree of nodes, walked, counted and looked at by the
// functions the routes use, and what comes out is driven on to the step that
// types or clears.

package dev.smix.runner

import dev.smix.runner.FocusInTarget.Place
import dev.smix.runner.FocusInTarget.Seen
import dev.smix.runner.FocusInTarget.Sharing
import dev.smix.runner.FocusInTarget.Tapped
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

private const val WIDTH = 400
private const val HEIGHT = 800

class SharedNameTest {
    /** Equal when the node is, as two reads of one accessibility node are. */
    private class El(val node: FocusInTarget.Node, vararg val kids: El) {
        override fun equals(other: Any?) = other is El && other.node == node
        override fun hashCode() = node.hashCode()
    }

    private fun field(res: String?, desc: String?, top: Int, bottom: Int, vararg kids: El) =
        El(FocusInTarget.nodeOf(res, desc, "typed so far", "android.widget.EditText", 0, top, 100, bottom, true), *kids)

    private fun view(res: String?, desc: String?, text: String?, top: Int, bottom: Int, vararg kids: El) =
        El(FocusInTarget.nodeOf(res, desc, text, "android.view.View", 0, top, 100, bottom, false), *kids)

    private fun pathTo(at: El, want: El): List<El>? {
        if (at === want) return listOf(at)
        return at.kids.firstNotNullOfOrNull { pathTo(it, want) }?.let { it + at }
    }

    private class Asked(var walks: Int = 0, var boxes: Int = 0, var walked: FocusInTarget.Carriers? = null)

    /** What the route reads, over [windows]; null stands for a window that could not be fetched. */
    private fun walk(t: Tapped, windows: List<El?>): FocusInTarget.Carriers {
        val tally = FocusTally(t)
        fun visit(e: El?) {
            if (e == null) return tally.missed()
            tally.enter(e.node)
            e.kids.forEach(::visit)
            tally.leave()
        }
        windows.forEach(::visit)
        return tally.carriers()
    }

    private fun look(
        windows: List<El?>,
        focused: El?,
        t: Tapped?,
        box: IntArray? = null,
        accepted: FocusInTarget.Next.GoOn<El>? = null,
        asked: Asked = Asked(),
    ): FocusInTarget.Look<El> = FocusLook.look(
        focused,
        t,
        FocusInTarget.placeOf(t?.point, WIDTH, HEIGHT, box),
        accepted,
        FocusLook.Reads(
            node = { it.node },
            chain = { e, _ -> windows.filterNotNull().firstNotNullOf { pathTo(it, e) }.map { it.node } },
            carriers = { name -> asked.walks++; walk(name, windows).also { asked.walked = it } },
            box = { asked.boxes++; FocusInTarget.Box.InBox },
        ),
    )

    /** What each route did: how many times it typed, how many times it cleared, and the refusal's body. */
    private data class Did(val typed: Int, val cleared: Int, val body: String?)

    private fun drive(look: FocusInTarget.Look<El>): Did {
        var now = 0L
        val next = FocusInTarget.next(FocusInTarget.waitFocus(300, { look }, { now }, { now += it }))
        var typed = 0
        var cleared = 0
        var body: String? = null
        AfterFocus.input(next, { body = AfterFocus.refusal(it).body }, { error("a field held the focus") }) { typed++ }
        AfterFocus.clear(next, { assertEquals(body, AfterFocus.refusal(it).body) }, { error("a field held the focus") }, { error("not spent") }) { cleared++ }
        return Did(typed, cleared, body)
    }

    private fun saw(body: String?): String = JSONObject(body!!).getString("saw")

    private fun at(y: Int) = FocusInTarget.Point(0.125, y.toDouble() / HEIGHT)

    private fun root(vararg kids: El) = view(null, null, null, 0, HEIGHT, *kids)

    private val placeDecides = "so the place of the tap decides and the focused field does not hold it"
    private val noPlace = "and the request sent no place, so nothing tells them apart"

    /** The four ways two fields go by one name, and what names them; the focus is in the second. */
    private fun twins(): List<Triple<String, Pair<El, El>, Tapped>> {
        val byId = field("com.app:id/qty", null, 100, 150) to field("com.app:id/qty", null, 200, 250)
        val byLabel = field(null, "Quantity", 100, 150) to field(null, "Quantity", 200, 250)
        val bare = field(null, null, 100, 150) to field(null, null, 200, 250)
        val inWords = field(null, null, 100, 150) to field(null, null, 200, 250)
        return listOf(
            Triple("identifier", byId, Tapped("qty", null, null)),
            Triple("label", byLabel, Tapped(null, "Quantity", null)),
            Triple("ancestor", bare, Tapped("form", null, null)),
            Triple("words", inWords, Tapped(null, null, "Quantity")),
        )
    }

    private fun screenOf(name: String, pair: Pair<El, El>): El = when (name) {
        "ancestor" -> root(view("com.app:id/form", null, null, 90, 260, pair.first, pair.second))
        "words" -> root(view(null, null, "Quantity", 100, 150, pair.first), view(null, null, "Quantity", 200, 250, pair.second))
        else -> root(pair.first, pair.second)
    }

    @Test
    fun a_focus_in_the_twin_the_tap_missed_is_refused_before_anything_is_typed_or_cleared() {
        val rows = twins()
        assertEquals(4, rows.size)
        for ((name, pair, t) in rows) {
            val windows = listOf(screenOf(name, pair))
            val asked = Asked()
            val did = drive(look(windows, pair.second, t.copy(point = at(125)), asked = asked))
            assertEquals(name, 0 to 0, did.typed to did.cleared)
            assertEquals(name, 1 to 0, asked.walks to asked.boxes)
            assertTrue(name, saw(did.body).endsWith("after 300ms; 2 fields carry the name that was tapped, $placeDecides"))
            assertEquals(name, true, JSONObject(did.body!!).getBoolean("sharedName"))
            // the point inside the focused one keeps it, by its place; the
            // host says the name is shared, and the word says the place kept it
            val keptAsked = Asked()
            val kept = look(windows, pair.second, t.copy(point = at(225), shared = true), asked = keptAsked)
            assertEquals(name, "inBox", kept.judged)
            assertEquals(name, Did(1, 1, null), drive(kept))
            // a chain that carries the name and holds the place needs no walk
            assertEquals(name, 0, keptAsked.walks)
        }
    }

    @Test
    fun with_no_place_even_the_twin_that_was_meant_is_refused() {
        for ((name, pair, t) in twins()) {
            val windows = listOf(screenOf(name, pair))
            for (focused in listOf(pair.first, pair.second)) {
                val did = drive(look(windows, focused, t))
                assertEquals(name, 0 to 0, did.typed to did.cleared)
                assertTrue(name, saw(did.body).endsWith("; 2 fields carry the name that was tapped, $noPlace"))
            }
        }
    }

    @Test
    fun the_body_of_a_shared_name_verbatim() {
        val a = field("com.app:id/qty", null, 100, 150)
        val b = field("com.app:id/qty", null, 200, 250)
        val start = """{"ok":false,"error":"focus_not_in_target","focused":{"identifier":"qty","type":"android.widget.EditText","frame":[0,200,100,50]},"tappedTakesText":true,"sharedName":true,"waitedMs":300,"saw":"the focus is in android.widget.EditText qty at [0, 200, 100, 50], not in what was tapped, after 300ms; """
        val placed = drive(look(listOf(root(a, b)), b, Tapped("qty", null, null, at(125)))).body!!
        assertTrue(placed, sameJson("""${start}2 fields carry the name that was tapped, so the place of the tap decides and the focused field does not hold it"}""", placed))
        val bare = drive(look(listOf(root(a, b)), b, Tapped("qty", null, null))).body!!
        assertTrue(bare, sameJson("""${start}2 fields carry the name that was tapped, and the request sent no place, so nothing tells them apart"}""", bare))
        assertEquals(0, (placed + bare).windowed(5).count { it == "typed" })
    }

    @Test
    fun several_elements_over_no_field_are_told_as_elements_and_go_by_the_place() {
        // a frame beside its input in the tree, and a caption that repeats its name
        val frame = view(null, "Email", null, 90, 160)
        val caption = view(null, "Email", null, 60, 80)
        val input = field(null, null, 100, 150)
        val windows = listOf(root(frame, caption, input))
        val t = Tapped(null, "Email", null)
        assertEquals("inBox", look(windows, input, t.copy(point = at(125))).judged)
        val did = drive(look(windows, input, t.copy(point = at(70))))
        assertEquals(0 to 0, did.typed to did.cleared)
        assertTrue(did.body, saw(did.body).endsWith("; 2 elements carry the name that was tapped, $placeDecides"))
        assertEquals(true, JSONObject(did.body!!).getBoolean("sharedName"))
        // one of them alone is judged by its frame, with no place sent
        assertEquals("in", look(listOf(root(frame, input)), input, t).judged)
        val below = drive(look(listOf(root(caption, input)), input, t))
        assertEquals(false, JSONObject(below.body!!).has("sharedName"))
    }

    @Test
    fun the_tally_counts_a_field_once() {
        val t = Tapped("search", "Search", null)
        fun fields(vararg roots: El?) = walk(t, roots.toList()).let { it.identifierFields to it.labelOrWordsFields }
        val input = field(null, null, 110, 140)
        // a named search field around its one input, itself taking text
        assertEquals(1 to 0, fields(field("com.app:id/search", null, 100, 150, input)))
        assertEquals(1 to 0, fields(field("com.app:id/search", null, 100, 150, view(null, null, null, 100, 150, input))))
        // an editable parent over two inputs
        assertEquals(2 to 0, fields(field("com.app:id/search", null, 100, 260, input, field(null, null, 200, 250))))
        // a wrapper that takes no text, and a name on both it and its field
        assertEquals(1 to 0, fields(view("com.app:id/search", null, null, 100, 150, input)))
        assertEquals(1 to 0, fields(view("com.app:id/search", null, null, 100, 150, field("com.app:id/search", null, 110, 140))))
        // the label is counted apart from the identifier, and a field outside is in neither
        assertEquals(1 to 2, fields(field("com.app:id/search", null, 0, 50), view(null, "Search", null, 100, 260, input, field("com.app:id/other", null, 200, 250)), field(null, null, 300, 350)))
        // a field after a subtree is not under it
        assertEquals(1 to 0, fields(root(view("com.app:id/search", null, null, 100, 150, input), field(null, null, 200, 250))))
    }

    @Test
    fun one_field_goes_by_its_name_wherever_the_keyboard_moved_it() {
        val alone = field("com.app:id/email", null, 300, 350)
        assertEquals("in", look(listOf(root(alone, field(null, null, 100, 150))), alone, Tapped("email", null, null, at(700))).judged)
        val input = field(null, null, 310, 340)
        val wrapped = listOf(root(view(null, "Email", null, 300, 350, input)))
        assertEquals("in", look(wrapped, input, Tapped(null, "Email", null, at(700))).judged)
        val inner = field(null, null, 310, 340)
        val search = listOf(root(field("com.app:id/search", null, 300, 350, inner)))
        assertEquals("in", look(search, inner, Tapped("search", null, null, at(700))).judged)
    }

    @Test
    fun overlapping_the_box_does_not_admit_a_neighbour() {
        val a = field("com.app:id/qty", null, 100, 150)
        val b = field("com.app:id/qty", null, 200, 250)
        val c = field("com.app:id/notes", null, 145, 185)
        val box = intArrayOf(0, 100, 100, 150)
        assertTrue(RunnerWire.focusAccepts(0, 145, 100, 185, box))
        val windows = listOf(root(a, b, c))
        for (t in listOf(Tapped("qty", null, null, at(125)), Tapped("qty", null, null))) {
            val asked = Asked()
            val did = drive(look(windows, c, t, box, asked = asked))
            assertEquals(0 to 0, did.typed to did.cleared)
            assertEquals(0, asked.boxes)
        }
        assertEquals("inBox", look(windows, a, Tapped("qty", null, null, shared = true), box).judged)
        assertEquals("in", look(windows, a, Tapped("qty", null, null), box).judged)
    }

    @Test
    fun the_point_that_was_tapped_wins_over_the_centre_of_the_box() {
        val box = intArrayOf(0, 100, 100, 150)
        assertEquals(Place(50, 225), FocusInTarget.placeOf(at(225), WIDTH, HEIGHT, box))
        assertEquals(Place(50, 125), FocusInTarget.placeOf(null, WIDTH, HEIGHT, box))
        assertEquals(null, FocusInTarget.placeOf(null, WIDTH, HEIGHT, null))
        val a = field("com.app:id/qty", null, 100, 150)
        val b = field("com.app:id/qty", null, 200, 250)
        assertEquals("inBox", look(listOf(root(a, b)), b, Tapped("qty", null, null, at(225), shared = true), box).judged)
        // the edge of a field is in it
        assertEquals("inBox", look(listOf(root(a, b)), b, Tapped("qty", null, null, at(200), shared = true)).judged)
    }

    @Test
    fun the_field_that_was_accepted_is_read_back_without_being_counted_again() {
        val t = Tapped("qty", null, null, at(125), shared = true)
        val a = field("com.app:id/qty", null, 100, 150)
        val b = field("com.app:id/qty", null, 200, 250)
        val first = Asked()
        val windows = listOf(root(a, b))
        val kept = look(windows, a, t, asked = first)
        // it carries the name and holds the place: kept with no walk
        assertEquals(0, first.walks)
        val accepted = FocusInTarget.Next.GoOn(a, kept.judged)
        // where it stands now, and the box and the name, are not asked for
        for (tapped in listOf(t, t.copy(point = at(700)), Tapped("gone", null, null), null)) {
            val again = Asked()
            val look = look(windows, a, tapped, accepted = accepted, asked = again)
            assertTrue(look.node === a)
            assertEquals("inBox", look.judged)
            assertEquals(0 to 0, again.walks to again.boxes)
        }
        // each look is handed another object for the same node
        val reread = Asked()
        assertEquals("inBox", look(windows, field("com.app:id/qty", null, 100, 150), t.copy(point = at(700)), accepted = accepted, asked = reread).judged)
        assertEquals(0, reread.walks)
        val other = Asked()
        assertEquals(null, look(windows, b, t, accepted = accepted, asked = other).node)
        assertEquals(1, other.walks)
    }

    @Test
    fun a_field_that_carries_the_identifier_is_not_counted_by_label_when_its_window_is_not_fetched() {
        val t = Tapped("qty", "Quantity", null)
        val focused = field("com.app:id/qty", null, 100, 150)
        val others = root(field(null, "Quantity", 200, 250), field(null, "Quantity", 300, 350))
        val chain = listOf(focused.node)
        assertEquals(Seen.In, FocusInTarget.decide(chain, { walk(t, listOf(null, others)) }, t))
    }

    @Test
    fun a_look_with_no_focused_field_walks_nothing() {
        val asked = Asked()
        val none = look(listOf(root(field("com.app:id/qty", null, 100, 150))), null, Tapped("qty", null, null), asked = asked)
        assertEquals(FocusInTarget.Look<El>(null, null, null), none)
        assertEquals(0, asked.walks)
        assertEquals("smix-runner: fill-focus-look ms=3 walkMs=- seen=noFocusSeen count=- why=-", FocusLook.line(3, null, null, none))
    }

    @Test
    fun a_window_that_was_not_fetched_takes_no_yes_away_and_is_told() {
        val t = Tapped("qty", null, null)
        val a = field("com.app:id/qty", null, 100, 150)
        val b = field("com.app:id/qty", null, 200, 250)
        fun line(windows: List<El?>): String {
            val asked = Asked()
            val look = look(windows, a, t, asked = asked)
            return FocusLook.line(9, 4, asked.walked, look)
        }
        val lines = listOf(
            line(listOf(root(a), null)) to "smix-runner: fill-focus-look ms=9 walkMs=4 seen=in count=partial why=-",
            line(listOf(root(a))) to "smix-runner: fill-focus-look ms=9 walkMs=4 seen=in count=full why=-",
            line(listOf(root(a, b), null)) to "smix-runner: fill-focus-look ms=9 walkMs=4 seen=elsewhere count=partial why=-",
        )
        for ((got, want) in lines) assertEquals(want, got)
        val gone = look(listOf(root(a)), a, Tapped("gone", null, null))
        assertEquals("inBox", FocusLook.word(gone))
        val unseen = FocusInTarget.lookAt(a, a.node, Seen.TappedNotSeen, null) { FocusInTarget.Box.NoBox }
        assertEquals("tappedNotSeen", FocusLook.word(unseen))
        assertEquals("-", FocusLook.word(FocusInTarget.lookAt(a, a.node, null, null) { FocusInTarget.Box.NoBox }))
    }

    @Test
    fun a_shared_name_seen_is_the_count_and_what_was_counted() {
        val a = field("com.app:id/qty", null, 100, 150)
        val b = field("com.app:id/qty", null, 200, 250)
        val t = Tapped("qty", null, null)
        assertEquals(Seen.Several(2, Sharing.FIELDS), FocusInTarget.decide(listOf(a.node), { walk(t, listOf(a, b)) }, t))
        val shown = view("com.app:id/qty", null, null, 100, 150)
        val c = field(null, null, 110, 140)
        assertEquals(Seen.Several(3, Sharing.ELEMENTS), FocusInTarget.decide(listOf(c.node), { walk(t, listOf(shown, shown, shown, c)) }, t))
    }
}
