package dev.smix.runner

import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/// A bar that a chart draws itself and only accessibility knows, as the
/// probe lists it: a child of the chart that lets touches through, under
/// the chart's child Views. The chart decides its touches in its own code.
class HitChainVirtualTest {
    private fun bar(touch: String = "through") =
        """{"id":-1,"resourceId":"bar-1","className":"android.view.View","touch":"$touch",
            "bounds":[0,0,400,100],"visibleBounds":[0,0,400,100],"children":[]}"""

    private fun view(id: String, touch: String) =
        """{"id":-1,"resourceId":"$id","className":"android.view.View","touch":"$touch",
            "bounds":[0,0,400,100],"visibleBounds":[0,0,400,100],"children":[]}"""

    private fun chart(touch: String, vararg children: String) =
        """{"id":-1,"resourceId":"chart","className":"a.Chart","touch":"$touch",
            "bounds":[0,0,400,300],"visibleBounds":[0,0,400,300],"children":[${children.joinToString(",")}]}"""

    private fun tap(vararg page: String): HitChain.Found {
        val probe = HitChain.nodesFromProbe(
            JSONArray(
                """[{"id":-1,"resourceId":"page","className":"android.widget.FrameLayout","touch":"through",
                    "bounds":[0,0,400,800],"visibleBounds":[0,0,400,800],"children":[${page.joinToString(",")}]}]""",
            ),
        )
        val windows = HitChain.withProbe(emptyList(), "a.app", probe, HitChain.Box(0, 0, 400, 800))
        return HitChain.find(windows, 200, 50)
    }

    private fun ids(f: HitChain.Found) = f.entries.map { it.id }

    @Test
    fun a_bar_is_under_the_point_when_its_chart_is_what_the_touch_reaches() {
        val found = tap(chart("maybe", bar()))
        assertTrue("$found", "bar-1" in ids(found))
        assertTrue("$found", "chart" in ids(found))
    }

    @Test
    fun a_bar_is_not_under_the_point_when_a_child_view_of_the_chart_takes_it() {
        val found = tap(chart("maybe", bar(), view("button", "takes")))
        assertEquals("$found", "button", ids(found).first())
        assertFalse("$found", "bar-1" in ids(found))
    }

    @Test
    fun a_bar_is_not_under_the_point_when_something_covers_its_chart() {
        val found = tap(chart("maybe", bar()), view("cover", "takes"))
        assertEquals("$found", "cover", ids(found).first())
        assertFalse("$found", "bar-1" in ids(found))
    }

    @Test
    fun a_bar_does_not_make_its_chart_take_a_touch() {
        val found = tap(view("behind", "takes"), chart("through", bar()))
        assertTrue("$found", "behind" in ids(found))
    }

    private fun drawn(id: String, box: String, label: String = "", children: String = "", text: String = "") =
        """{"id":-1,"resourceId":"$id","contentDescription":"$label","text":"$text","className":"android.view.View","touch":"through",
            "virtual":true,"bounds":$box,"visibleBounds":$box,"children":[$children]}"""

    private val whole = drawn("", "[0,0,400,300]", label = "the whole chart")

    private fun each(f: HitChain.Found) = f.several.map { of -> of.map { e -> listOf(e.id, e.label, e.text).first { it.isNotEmpty() } } }

    private fun several(f: HitChain.Found) = each(f).flatten()

    @Test
    fun paths_whose_rectangles_overlap_at_the_point_are_all_named() {
        val found = tap(chart("maybe", whole, drawn("path-1", "[0,0,300,200]"), drawn("path-2", "[100,0,400,90]"), drawn("path-3", "[0,200,400,300]")))
        assertEquals("$found", listOf("path-2", "path-1"), several(found))
        // which one is in doubt, not whether the touch reached the chart
        assertNull("$found", found.uncertain)
        assertTrue("$found", "path-1" in ids(found))
    }

    @Test
    fun one_bar_under_the_point_is_no_choice_and_the_node_for_the_whole_chart_is_no_second() {
        assertEquals(emptyList<String>(), several(tap(chart("maybe", whole, drawn("bar-1", "[0,0,400,100]"), drawn("bar-2", "[0,100,400,200]")))))
    }

    @Test
    fun a_shape_named_only_by_its_text_is_one_of_them() {
        val byText = drawn("", "[0,0,400,100]", text = "Mon 12")
        val both = listOf(drawn("", "[0,0,300,90]", text = "Tue 8"), drawn("path-2", "[100,0,400,90]"))
        val named = both.map { several(tap(chart("maybe", byText, it))) }
        assertEquals(listOf(listOf("Tue 8", "Mon 12"), listOf("path-2", "Mon 12")), named)
    }

    @Test
    fun a_password_the_chart_draws_is_named_by_what_the_probe_lists_for_it() {
        val pin = drawn("", "[0,0,400,100]", text = "•••••••")
        assertEquals(listOf("path-2", "•••••••"), several(tap(chart("maybe", pin, drawn("path-2", "[100,0,400,90]")))))
    }

    @Test
    fun a_chart_that_lets_touches_through_still_has_several_shapes_at_the_point() {
        val paths = arrayOf(drawn("path-1", "[0,0,300,200]"), drawn("path-2", "[100,0,400,90]"))
        val card = { touch: String, inside: String ->
            """{"id":-1,"resourceId":"card","className":"a.Card","touch":"$touch",
                "bounds":[0,0,400,300],"visibleBounds":[0,0,400,300],"children":[$inside]}"""
        }
        val onACard = tap(card("takes", chart("through", *paths)))
        assertEquals("$onACard", listOf(listOf("path-2", "path-1")), each(onACard))
        val deeper = tap(card("takes", card("through", chart("through", *paths))))
        assertEquals("$deeper", listOf(listOf("path-2", "path-1")), each(deeper))
    }

    @Test
    fun the_shapes_of_two_charts_at_the_point_are_told_apart() {
        val line = chart("maybe", drawn("line-1", "[0,0,400,100]"), drawn("line-2", "[0,0,400,90]"))
        val bars = chart("through", drawn("bar-1", "[0,0,400,100]"), drawn("bar-2", "[0,0,400,90]"))
        val found = tap(line, bars)
        assertEquals("$found", setOf(listOf("bar-2", "bar-1"), listOf("line-2", "line-1")), each(found).toSet())
        // one element each is no choice of either chart
        assertEquals(emptyList<String>(), several(tap(chart("maybe", drawn("line-1", "[0,0,400,100]")), chart("through", drawn("bar-1", "[0,0,400,100]")))))
    }

    @Test
    fun an_element_for_the_whole_chart_counts_unless_it_has_no_id_and_is_exactly_as_large() {
        val bar = drawn("bar-1", "[0,0,400,100]")
        val text = drawn("", "[0,0,400,300]", text = "the whole chart")
        val padded = drawn("", "[8,0,392,300]", label = "the whole chart")
        val withId = drawn("all", "[0,0,400,300]")
        val named = listOf(whole, text, padded, withId).map { several(tap(chart("maybe", it, bar))) }
        assertEquals(listOf(listOf(), listOf(), listOf("bar-1", "the whole chart"), listOf("bar-1", "all")), named)
    }

    @Test
    fun a_part_drawn_inside_another_is_the_one_touched() {
        val inner = drawn("day", "[150,0,250,100]")
        assertEquals(emptyList<String>(), several(tap(chart("maybe", drawn("week", "[0,0,400,100]", children = inner)))))
    }

    @Test
    fun a_part_drawn_outside_its_group_is_found_there() {
        val group = drawn("group", "[0,0,40,100]", children = drawn("path-2", "[150,0,300,100]"))
        val found = tap(chart("maybe", drawn("path-1", "[0,0,300,90]"), group))
        assertEquals("$found", listOf("path-2", "path-1"), several(found))
        assertTrue("$found", "path-2" in ids(found))
        assertFalse("$found", "group" in ids(found))
    }

    @Test
    fun real_views_that_overlap_are_no_choice_of_the_view_holding_them() {
        assertEquals(emptyList<String>(), several(tap(chart("maybe", view("label", "through"), view("icon", "through")))))
    }

    @Test
    fun paths_under_a_view_that_takes_the_touch_are_not_named() {
        val found = tap(chart("maybe", drawn("path-1", "[0,0,400,100]"), drawn("path-2", "[0,0,400,90]"), view("button", "takes")))
        assertEquals("$found", emptyList<String>(), several(found))
    }

    @Test
    fun a_target_that_left_is_still_refused_where_several_others_are() {
        val found = tap(chart("maybe", drawn("path-1", "[0,0,400,100]"), drawn("path-2", "[0,0,400,90]")))
        val reading = HitChain.Reading.Read(HitChain.Reader.SEMANTICS, found.entries, found.under, found.uncertain, found.several)
        val left = AimCheck.Target("path-9", "", HitChain.Box(0, 0, 400, 100))
        assertTrue("$found", AimCheck.gone(left, reading)!!.startsWith("id=chart"))
    }
}
