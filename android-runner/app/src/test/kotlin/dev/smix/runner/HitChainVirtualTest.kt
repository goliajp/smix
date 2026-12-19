package dev.smix.runner

import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
}
