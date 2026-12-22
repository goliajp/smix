package dev.smix.probe

import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * A consumer's camera list: a card, the player an `AndroidView` hosts
 * inside it, and a walkthrough button Compose draws over the player.
 */
class HostedNestingTest {
    private fun node(
        tag: String?,
        b: Bounds,
        children: List<ProbeNode> = emptyList(),
        resourceId: String? = null,
    ) = ProbeNode(
        id = 0,
        testTag = tag,
        resourceId = resourceId,
        text = null,
        hint = null,
        editableText = null,
        inputText = null,
        contentDescription = null,
        role = null,
        className = null,
        bounds = b,
        visibleBounds = b,
        focused = false,
        enabled = true,
        visible = true,
        actions = emptyList(),
        children = children,
    )

    private val screen = Bounds(0, 0, 1080, 2340)
    private val cardBox = Bounds(42, 1251, 1038, 1874)
    private val buttonBox = Bounds(300, 1500, 800, 1600)
    private val player = node(null, Bounds(42, 1251, 1038, 1874), resourceId = "view_player_status")
    private val header = node("header", Bounds(0, 0, 1080, 200))
    private val card = node("feed-camera-cam-hallway", cardBox, listOf(node("walkthrough-advance", buttonBox)))

    private fun tags(n: ProbeNode): List<String> = n.children.map { it.testTag ?: it.resourceId ?: "?" }

    @Test
    fun a_hosted_view_goes_under_the_node_that_holds_it_beneath_its_children() {
        val nested = HostedNesting.nest(node("root", screen, listOf(header, card)), listOf(player))
        assertEquals(listOf("header", "feed-camera-cam-hallway"), tags(nested))
        assertEquals(listOf("view_player_status", "walkthrough-advance"), tags(nested.children[1]))
    }

    @Test
    fun of_two_siblings_that_hold_it_the_smaller_does() {
        val outer = node("list", Bounds(0, 1000, 1080, 2340))
        val nested = HostedNesting.nest(node("root", screen, listOf(outer, card)), listOf(player))
        assertEquals(listOf("view_player_status", "walkthrough-advance"), tags(nested.children[1]))
        assertEquals(emptyList<String>(), tags(nested.children[0]))
    }

    @Test
    fun a_view_no_node_holds_goes_under_the_root_beneath_everything() {
        val wide = node(null, Bounds(0, 0, 1080, 2340), resourceId = "overlay")
        val nested = HostedNesting.nest(node("root", screen, listOf(header, card)), listOf(wide))
        assertEquals(listOf("overlay", "header", "feed-camera-cam-hallway"), tags(nested))
    }

    /** The order each named node says in [json], null for one that says none. */
    private fun orders(json: String): Map<String, Int?> {
        val said = mutableMapOf<String, Int?>()
        fun walk(nodes: JSONArray) {
            for (i in 0 until nodes.length()) {
                val n = nodes.getJSONObject(i)
                val name = n.optString("testTag").ifEmpty { n.optString("resourceId") }
                said[name] = if (n.has("drawingOrder")) n.getInt("drawingOrder") else null
                walk(n.getJSONArray("children"))
            }
        }
        walk(JSONArray(json))
        return said
    }

    @Test
    fun a_node_says_its_place_only_where_what_is_drawn_is_known() {
        val chrome = node(null, buttonBox, resourceId = "chrome")
        val video = player.copy(children = listOf(node(null, cardBox, resourceId = "surface"), chrome))
        val footer = node("footer", Bounds(0, 2200, 1080, 2340))
        val nested = HostedNesting.nest(node("root", screen, listOf(header, card, footer)), listOf(video))
        val expected = mapOf(
            // a window's root has no siblings
            "root" to null,
            "header" to 1,
            // the hosted View's holder is a guess, so its own place is not said
            "feed-camera-cam-hallway" to null,
            "view_player_status" to null,
            // the Views inside it are drawn in their order
            "surface" to 1,
            "chrome" to 2,
            "walkthrough-advance" to 2,
            "footer" to 3,
        )
        assertEquals(expected, orders(listOf(nested).toWireJson()))
    }

    /** Which of the two is on top is not known, whichever was added first. */
    @Test
    fun two_hosted_views_that_overlap_say_no_place() {
        val map = node(null, Bounds(0, 200, 1080, 1200), resourceId = "map")
        val badge = node(null, Bounds(100, 300, 300, 400), resourceId = "badge")
        for (added in listOf(listOf(map, badge), listOf(badge, map))) {
            val said = orders(listOf(HostedNesting.nest(node("root", screen, listOf(header)), added)).toWireJson())
            assertEquals(setOf("root", "header", "map", "badge"), said.keys)
            assertEquals(listOf(null, null), listOf(said["map"], said["badge"]))
        }
    }

    @Test
    fun a_node_known_only_to_accessibility_says_no_place() {
        val bar = node(null, buttonBox, resourceId = "bar").copy(virtual = true)
        val root = node("root", screen, listOf(bar, header))
        assertEquals(mapOf("root" to null, "bar" to null, "header" to 2), orders(listOf(root).toWireJson()))
    }
}
