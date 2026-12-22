package dev.smix.probe

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A View hosted by Compose is part of the screen, and the decisions about
 * what to say about it are made here rather than in the walk.
 *
 * The walk needs a device; these do not. Everything that can be gotten
 * wrong about an interop node — its name, whether it is reported at all,
 * and which rectangle is its — is a function of values, so it is judged
 * without an emulator and the walk is left with nothing to decide.
 *
 * The defect, reported from a consumer's Android round (2026-09-22): a
 * player's chrome inside an `AndroidView` was addressable through the
 * accessibility path and vanished the moment the app carried the probe,
 * because the probe walked semantics children and nothing else.
 */
class InteropNodeTest {
    // Where a hosted View starts, by structure rather than by one
    // internal class name. Under a Compose root, Compose's own containers
    // are Compose's classes; the first View that is not one is what the
    // app handed `AndroidView`. The holder used to be recognised by
    // comparing against `AndroidViewHolder`'s name, which is `internal`
    // and can change in any Compose release (open-items J1).
    @Test
    fun `compose's own containers are compose-owned, whatever they are called`() {
        for (name in listOf(
            "androidx.compose.ui.viewinterop.AndroidViewHolder",
            "androidx.compose.ui.viewinterop.ViewFactoryHolder",
            "androidx.compose.ui.platform.AndroidViewsHandler",
            "androidx.compose.ui.platform.ViewLayerContainer",
            "androidx.compose.ui.viewinterop.SomeHolderARenameWouldIntroduce",
        )) {
            assertTrue(name, isComposeOwned(name, "androidx.compose.ui"))
        }
    }

    @Test
    fun `an app's view is not compose-owned`() {
        for (name in listOf(
            "androidx.media3.ui.PlayerView",
            "android.widget.Button",
            "com.example.player.ChromeView",
            // A prefix is not a package: this is a different one.
            "androidx.compose.uix.Lookalike",
        )) {
            assertFalse(name, isComposeOwned(name, "androidx.compose.ui"))
        }
    }

    @Test
    fun `a resource name is reported the way the accessibility path reports it`() {
        // The same rule as RunnerWire.shortResourceId, which is what
        // `smix find id:btn_player_fullscreen` has always matched against.
        // Two one-line copies rather than a dependency: the probe is a
        // separate published artifact and must not pull the runner in.
        assertEquals(
            "btn_player_fullscreen",
            shortResourceName("dev.smix.fixture:id/btn_player_fullscreen"),
        )
    }

    @Test
    fun `a name with no id segment is left alone`() {
        assertEquals("already_short", shortResourceName("already_short"))
    }

    @Test
    fun `an interop view carries the fields the accessibility path carries`() {
        val n = interopNode(
            resourceId = "btn_player_fullscreen",
            contentDescription = "Full screen",
            text = null,
            hint = null,
            className = "android.widget.ImageButton",
            layout = Bounds(948, 934, 1039, 1025),
            clip = Bounds(0, 0, 1080, 2340),
            placed = true,
            focused = false,
            enabled = true,
            children = emptyList(),
        )
        assertNotNull("an ordinary interop view was not reported at all", n)
        assertEquals("btn_player_fullscreen", n!!.resourceId)
        assertEquals("Full screen", n.contentDescription)
        assertEquals("android.widget.ImageButton", n.className)
        assertEquals(Bounds(948, 934, 1039, 1025), n.bounds)
        assertTrue("a fully visible view was reported as not visible", n.visible)
    }

    @Test
    fun `a node nobody has placed is not reported, because its position would be invented`() {
        // The consumer's case: a LazyColumn row two days down the list,
        // composed for prefetch and never placed, reported at
        // [0,533,1080,743] — a rectangle that was not anywhere.
        assertNull(
            "an unplaced node was given a rectangle",
            interopNode(
                resourceId = "row_far_away",
                contentDescription = null,
                text = "24 Sep",
                hint = null,
                className = "android.widget.TextView",
                layout = Bounds(0, 533, 1080, 743),
                clip = Bounds(0, 0, 1080, 2340),
                placed = false,
                focused = false,
                enabled = true,
                children = emptyList(),
            ),
        )
    }

    @Test
    fun `a node clipped away entirely is reported, and reported as not visible`() {
        // Different from the one above, and the difference is the whole
        // point: there we do not know where it is, here we know exactly
        // where it is and that none of it shows. The accessibility path
        // keeps these too, with visible=false.
        val n = interopNode(
            resourceId = "row_scrolled_past",
            contentDescription = null,
            text = "yesterday",
            hint = null,
            className = "android.widget.TextView",
            layout = Bounds(0, 2400, 1080, 2500),
            clip = Bounds(0, 0, 1080, 2340),
            placed = true,
            focused = false,
            enabled = true,
            children = emptyList(),
        )
        assertNotNull("a placed but clipped node was dropped", n)
        assertEquals(
            "the rectangle that shows is not empty",
            0,
            n!!.visibleBounds.right - n.visibleBounds.left,
        )
        assertTrue("a node with nothing showing says it is visible", !n.visible)
    }

    @Test
    fun `a half-clipped node keeps the half that shows`() {
        val n = interopNode(
            resourceId = "row_half",
            contentDescription = null,
            text = "half",
            hint = null,
            className = "android.widget.TextView",
            layout = Bounds(0, 100, 1080, 300),
            clip = Bounds(0, 200, 1080, 2340),
            placed = true,
            focused = false,
            enabled = true,
            children = emptyList(),
        )
        assertNotNull("a placed, half-visible node was dropped", n)
        // Both rectangles, because the host asks two questions of them:
        // where to aim (the whole node) and how much of it can be seen
        // (the part inside the clip). Answering both with the clipped one
        // made every partly-visible row read as fully visible.
        assertEquals("the node's own rectangle", Bounds(0, 100, 1080, 300), n!!.bounds)
        assertEquals("the part that shows", Bounds(0, 200, 1080, 300), n.visibleBounds)
        assertTrue("a node half on screen says it is invisible", n.visible)
    }

    @Test
    fun `an empty field's hint travels as a hint, not as its text`() {
        // The accessibility reader reports a field's hint as placeholderValue
        // and its content as text; a probe that dropped the hint left
        // `text: "type here"` finding the fixture's field through one reader
        // and not the other (measured 2026-09-25, emulator-5554).
        val n = interopNode(
            resourceId = "fixture_input",
            contentDescription = null,
            text = null,
            hint = "type here",
            className = "android.widget.EditText",
            layout = Bounds(0, 189, 1080, 313),
            clip = Bounds(0, 0, 1080, 2340),
            placed = true,
            focused = false,
            enabled = true,
            children = emptyList(),
        )
        assertEquals("type here", n!!.hint)
        assertNull("an empty field was given its hint as content", n.text)
        assertTrue(
            "the wire does not carry the hint",
            listOf(n).toWireJson().contains("\"hint\":\"type here\""),
        )
    }

    @Test
    fun `an interop view says what the View says about focus and whether it is enabled`() {
        // Both were written as constants: `focused = false`, `enabled =
        // true`. With the probe reading a View window, `tapOn` on an
        // EditText followed by `inputText` found no focused field on every
        // run — the keyboard was up and the field held the caret, and the
        // tree said nothing had focus (measured 2026-09-25, emulator-5554,
        // the fixture's `fixture_input`).
        val n = interopNode(
            resourceId = "fixture_input",
            contentDescription = null,
            text = null,
            hint = "type here",
            className = "android.widget.EditText",
            layout = Bounds(0, 189, 1080, 313),
            clip = Bounds(0, 0, 1080, 2340),
            placed = true,
            focused = true,
            enabled = false,
            children = emptyList(),
        )
        assertTrue("a focused View was reported without focus", n!!.focused)
        assertTrue("a disabled View was reported as enabled", !n.enabled)
    }

    @Test
    fun `the wire has twenty-five fields`() {
        // A count, not "more than none". Sixteen is a fact about what the
        // host reads off this wire today; a field added or removed here
        // changes what every downstream reader sees, so it should cost one
        // deliberate edit in this file rather than pass unnoticed.
        //
        // Sixteen since `visibleBounds` joined `bounds`: one rectangle was
        // being asked both where the node is and how much of it shows, and
        // the second answer was wrong for every clipped node. Seventeen
        // since `hint`: an empty field's hint is what a person reads there,
        // and the accessibility reader carries it. Eighteen since `modal`:
        // which window takes every touch was guessed from the roots' sizes,
        // and a sheet smaller than the pages around it was taken for the one
        // in front. Nineteen since `touch`: whether a touch stops at a node
        // was read from its semantics actions alone, and a handle that drags
        // with no action was passed through to the zone under it.
        // Twenty-one since `selected` and `checked`: a flow could not ask
        // which tab is the selected one, and the probe said false for all.
        // Twenty-two since `virtual`: elements a View draws itself overlap as
        // rectangles, and only the View knows which one a touch was on.
        // Twenty-three since `windowFrame`: a root can be one row of a list,
        // and the host measures a field from the window the root is in.
        // Twenty-four since `placeIsDrawn`: the wire's `drawingOrder` is a
        // node's place in its list, left out where the list is a guess.
        // Twenty-five since `stateDescription`: what a control says of its
        // state ("3 of 5") was in neither reader's tree.
        assertEquals(25, ProbeNode::class.java.declaredFields.count { !it.isSynthetic })
    }
}

/**
 * Which rectangle is a semantics node's.
 *
 * The probe reported `positionOnScreen + size`, which is where the layout
 * put the node whether or not any of it is on screen. A consumer measured
 * the difference: a row in a `LazyColumn` reported at `[0,533,1080,743]`
 * with the screen showing it nowhere, and at `[284,1466,795,1550]` once
 * scrolled to. Compose has the other number — `boundsInWindow` is clipped
 * by every ancestor — and it is in window coordinates, so it has to be
 * moved to the screen's before it can be compared with anything.
 */
class VisibleRectTest {
    @Test
    fun `a node with nothing over it keeps its whole rectangle`() {
        assertEquals(
            Bounds(100, 300, 500, 400),
            visibleScreenRect(
                layoutOnScreen = Bounds(100, 300, 500, 400),
                clippedInWindow = Bounds(100, 236, 500, 336),
                window = Bounds(0, 64, 1080, 2340),
            ),
        )
    }

    @Test
    fun `a node the list has scrolled half out keeps the half that shows`() {
        // The viewport starts at y=300 on screen; the row runs 200..400.
        assertEquals(
            Bounds(0, 300, 1080, 400),
            visibleScreenRect(
                layoutOnScreen = Bounds(0, 200, 1080, 400),
                clippedInWindow = Bounds(0, 236, 1080, 336),
                window = Bounds(0, 64, 1080, 2340),
            ),
        )
    }

    @Test
    fun `a node scrolled out entirely has an empty rectangle`() {
        val r = visibleScreenRect(
            layoutOnScreen = Bounds(0, 2400, 1080, 2500),
            clippedInWindow = Bounds(0, 0, 0, 0),
            window = Bounds(0, 64, 1080, 2340),
        )
        assertEquals("a rectangle with nothing in it still has width", 0, r.right - r.left)
        assertEquals("a rectangle with nothing in it still has height", 0, r.bottom - r.top)
    }

    @Test
    fun `a View in a dialog's window shows where the dialog is on screen`() {
        // Measured: the fixture's native dialog is a window at (27,980) on
        // a 1080x2340 display, and its confirm button is laid out at
        // (773,1159)-(976,1308) on screen, which is (746,179)-(949,328) in
        // the dialog's window. Read as screen coordinates the two rectangles
        // missed each other and the button was reported as showing nowhere.
        // The window's size was not measured; this one holds the button.
        val layout = Bounds(773, 1159, 976, 1308)
        val clip = viewClipOnScreen(layout, Bounds(746, 179, 949, 328), windowPlace(27, 980, 0, 0, 1026, 380))
        assertEquals(layout, intersect(layout, clip))
    }

    @Test
    fun `a View in the activity's window is unmoved`() {
        val layout = Bounds(44, 236, 243, 346)
        assertEquals(layout, viewClipOnScreen(layout, Bounds(44, 236, 243, 346), windowPlace(0, 0, 0, 0, 1080, 2340)))
    }

    @Test
    fun `a View that shows nowhere has an empty clip at its own corner`() {
        val clip = viewClipOnScreen(Bounds(10, 20, 110, 120), null, windowPlace(27, 980, 0, 0, 1026, 380))
        assertEquals(Bounds(10, 20, 10, 20), clip)
    }

    // A tab that is the selected one and a switch that is on say so; a view
    // that cannot be checked says nothing about it.
    @Test
    fun `selected and checked reach the wire, checked only where it can be`() {
        fun view(selected: Boolean, checked: Boolean?) = interopNode(
            resourceId = "tab",
            contentDescription = null,
            text = "Info",
            hint = null,
            className = "android.widget.TextView",
            layout = Bounds(0, 0, 360, 120),
            clip = Bounds(0, 0, 1080, 2340),
            placed = true,
            focused = false,
            enabled = true,
            children = emptyList(),
            selected = selected,
            checked = checked,
        )!!
        val tab = listOf(view(selected = true, checked = null)).toWireJson()
        assertTrue(tab, tab.contains("\"selected\":true"))
        assertFalse(tab, tab.contains("\"checked\""))
        val switch = listOf(view(selected = false, checked = true)).toWireJson()
        assertTrue(switch, switch.contains("\"selected\":false"))
        assertTrue(switch, switch.contains("\"checked\":true"))
    }
}
