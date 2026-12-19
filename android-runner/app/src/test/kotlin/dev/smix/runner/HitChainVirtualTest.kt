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

    private fun drawn(id: String, box: String, label: String = "", children: String = "") =
        """{"id":-1,"resourceId":"$id","contentDescription":"$label","className":"android.view.View","touch":"through",
            "virtual":true,"bounds":$box,"visibleBounds":$box,"children":[$children]}"""

    private val whole = drawn("", "[0,0,400,300]", label = "the whole chart")

    private fun several(f: HitChain.Found) = f.several.map { it.id }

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
    fun a_part_drawn_inside_another_is_the_one_touched() {
        val inner = drawn("day", "[150,0,250,100]")
        assertEquals(emptyList<String>(), several(tap(chart("maybe", drawn("week", "[0,0,400,100]", children = inner)))))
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
