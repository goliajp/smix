package dev.smix.runner

import org.json.JSONArray
import org.json.JSONObject

/// Pure JSON assembly for /tree A11yNode payloads. The
/// AccessibilityNodeInfo walking stays in TreeBuilder (androidTest).
object TreeWire {
    /// Strip "<pkg>:id/" prefix so consumers match short ids literally.
    fun shortResourceId(vid: String): String = vid.substringAfter(":id/", vid)

    /// The role a window's own type decides, regardless of what class
    /// its root node happens to be.
    ///
    /// Only one so far, and it is the one that was missing: an
    /// input-method window is the software keyboard. `keyboardIsUp()`
    /// and `hide-keyboard` have read this window type for releases; the
    /// tree never carried it, so `role:keyboard` — which answers on iOS,
    /// where Apple types the keyboard 19 — timed out here while the
    /// keyboard was on screen. A form that works on one platform and
    /// silently does not on the other is the shape this project keeps
    /// finding, and the fix is always to make the quiet side answer.
    ///
    /// `AccessibilityWindowInfo.TYPE_INPUT_METHOD` is 2.
    fun roleForWindowType(windowType: Int): String? =
        if (windowType == 2) "keyboard" else null

    /// Whether `/tree?hollow=<app>` reports this window without walking it.
    ///
    /// The host reads the app through its probe and this tree for every
    /// window that is not the app's — the keyboard, the system bars,
    /// another app's dialog. The app's own window is then replaced by the
    /// probe's view of it, so walking it here was work thrown away — on
    /// the fixture's watch screen, 30 ms of reading became 19. The
    /// window itself is still reported — where it sits in
    /// the stack and whether it has the focus are what the host places
    /// the probe's tree by. Only an application window (type 1) of that
    /// package is ever hollow.
    fun leavesHollow(windowType: Int, pkg: String?, hollow: String?): Boolean =
        hollow != null && windowType == 1 && pkg == hollow

    /// Whether a window is the hollow app's by the ids its probe gave, so
    /// that its root need not be read at all.
    ///
    /// Reading an app window's root — even to learn whose it is — is
    /// answered by that app's main thread. While the app was busy every
    /// look waited for it: 3.5 s, measured on the fixture with its main
    /// thread held, for a window whose contents the host throws away.
    /// Only an application window is ever matched; an id the probe did
    /// not give is read the ordinary way.
    fun hollowById(windowType: Int, windowId: Int, appWindowIds: Set<Int>): Boolean =
        windowType == 1 && windowId in appWindowIds

    /// `touchable` is where the window takes touches, each rectangle as
    /// `[left, top, width, height]` in screen pixels — not its bounds: the
    /// keyboard's window spans the screen below the status bar and takes
    /// touches only on the keys. The area can be in pieces: in handwriting
    /// mode the keyboard takes touches on a toolbar by the field and a
    /// strip at the bottom, and a touch between them goes to the app. The
    /// wire carries each piece, and the one rectangle around them for a
    /// host that reads only that — all zero for a window that takes none.
    fun windowJson(windowType: Int, pkg: String?, focused: Boolean, layer: Int, touchable: List<IntArray>): JSONObject {
        val kind = when (windowType) {
            1 -> "application"
            2 -> "inputMethod"
            3 -> "system"
            else -> "other"
        }
        // The layer, because the list is not in screen order: the host
        // aims a touch at the part of an element no higher window covers.
        val around = if (touchable.isEmpty()) {
            intArrayOf(0, 0, 0, 0)
        } else {
            val left = touchable.minOf { it[0] }
            val top = touchable.minOf { it[1] }
            intArrayOf(left, top, touchable.maxOf { it[0] + it[2] } - left, touchable.maxOf { it[1] + it[3] } - top)
        }
        val o = JSONObject().put("kind", kind).put("focused", focused).put("layer", layer)
            .put("touchable", rectJson(around))
            .put("touchableRects", JSONArray(touchable.map(::rectJson)))
        if (pkg != null) o.put("package", pkg)
        return o
    }

    private fun rectJson(r: IntArray): JSONObject =
        JSONObject().put("x", r[0]).put("y", r[1]).put("w", r[2]).put("h", r[3])

    fun deriveRole(cls: String): String? {
        val tail = cls.substringAfterLast('.')
        return when {
            // Specific *Button subclasses must precede the endsWith
            // catch-all: with the order reversed, RadioButton (and
            // Toggle/CompoundButton) matched "button" and the radio
            // branch was dead — Selector::Role(radio) never matched on
            // Android.
            tail == "RadioButton" -> "radio"
            tail == "ToggleButton" || tail == "CompoundButton" -> "switch"
            tail == "Button" || tail == "ImageButton" || tail.endsWith("Button") -> "button"
            tail == "EditText" || tail.endsWith("EditText") -> "textField"
            tail == "ImageView" -> "image"
            tail == "Switch" || tail == "SwitchCompat" -> "switch"
            tail == "CheckBox" -> "checkBox"
            tail == "TextView" || tail.endsWith("TextView") -> "staticText"
            tail.contains("RecyclerView") || tail.contains("ListView") -> "scrollView"
            tail.contains("TabLayout") || tail == "TabHost" -> "tabBar"
            tail.contains("Toolbar") || tail.contains("ActionBar") -> "navigationBar"
            tail == "WebView" -> "webView"
            else -> null
        }
    }

    /// What a node that is no text field says of its state. A Compose field
    /// that is off or read-only is not editable to accessibility, and an
    /// empty one says "Empty" for its state; its class still says a field.
    fun stateValue(rawType: String, editable: Boolean, state: CharSequence?): String? =
        state?.toString()?.takeUnless { editable || deriveRole(rawType) == "textField" }

    fun nodeJson(
        rawType: String,
        identifier: String?,
        label: String?,
        text: String?,
        placeholder: String?,
        x: Int,
        y: Int,
        w: Int,
        h: Int,
        enabled: Boolean = true,
        selected: Boolean = false,
        hasFocus: Boolean,
        visible: Boolean = true,
        children: JSONArray,
        touch: IntArray? = null,
        checked: Boolean? = null,
        drawingOrder: Int = 0,
        takesTouches: Boolean = false,
        value: String? = null,
    ): JSONObject {
        val obj = JSONObject()
        obj.put("rawType", rawType)
        deriveRole(rawType)?.let { obj.put("role", it) }
        identifier?.takeIf { it.isNotEmpty() }?.let { obj.put("identifier", shortResourceId(it)) }
        label?.takeIf { it.isNotEmpty() }?.let { obj.put("label", it) }
        text?.takeIf { it.isNotEmpty() }?.let { obj.put("text", it) }
        placeholder?.takeIf { it.isNotEmpty() }?.let { obj.put("placeholderValue", it) }
        value?.takeIf { it.isNotEmpty() }?.let { obj.put("value", it) }
        obj.put(
            "bounds",
            JSONObject()
                .put("x", x)
                .put("y", y)
                .put("w", w.coerceAtLeast(0))
                .put("h", h.coerceAtLeast(0)),
        )
        // where a TouchDelegate on another view sends touches to this one
        touch?.let {
            obj.put(
                "touchBounds",
                JSONObject().put("x", it[0]).put("y", it[1]).put("w", it[2] - it[0]).put("h", it[3] - it[1]),
            )
        }
        // Android numbers siblings from 1 up; 0 is a node nobody placed, as
        // one a view describes only to accessibility
        if (drawingOrder > 0) obj.put("drawingOrder", drawingOrder)
        if (takesTouches) obj.put("takesTouches", true)
        obj.put("enabled", enabled)
        obj.put("selected", selected)
        checked?.let { obj.put("checked", it) }
        obj.put("hasFocus", hasFocus)
        obj.put("visible", visible)
        obj.put("children", children)
        return obj
    }

    /// Virtual root merging all attached windows into a single dump.
    // `unreadableWindows` is how many attached windows the walk could
    // not read a root out of. They used to be skipped in silence, and a
    // window missing from the tree looks exactly like an app with no
    // accessibility nodes — which is what a consumer concluded, after
    // several rounds of driving by pixel because of it.
    //
    // The root's rectangle is the DISPLAY, the same size a tap is turned
    // back into pixels with. Every selector tap divides a node's centre by
    // this rectangle and the runner multiplies it by the display, so the
    // two have to be one number. It used to be the union of the windows
    // that could be read, and with gesture navigation and a dialog in
    // front nothing reached the bottom of the screen: 1080x1396 on a
    // 1080x2340 display, and a dialog's confirm pressed at y=2122, below
    // a dialog ending at 1341 — which dismissed it, and was reported as a
    // tap.
    fun windowRootJson(
        displayWidth: Int,
        displayHeight: Int,
        children: JSONArray,
        unreadable: Unreadable = Unreadable(0, 0),
    ): JSONObject = JSONObject()
        .put("rawType", "android.view.WindowRoot")
        .put("bounds", JSONObject().put("x", 0).put("y", 0).put("w", displayWidth).put("h", displayHeight))
        .put("enabled", true)
        .put("selected", false)
        .put("hasFocus", false)
        .put("visible", true)
        .put("unreadableWindows", unreadable.all)
        .put("unreadableApplicationWindows", unreadable.application)
        .put("children", children)

    /// How many windows could not be read, and how many of them were
    /// application windows: only one of those can hold the app's elements,
    /// so a system or overlay window that cannot be read leaves an absence
    /// still judged. `AccessibilityWindowInfo.TYPE_APPLICATION` is 1.
    data class Unreadable(val all: Int, val application: Int)

    fun unreadableKinds(windowTypes: List<Int>): Unreadable =
        Unreadable(windowTypes.size, windowTypes.count { it == 1 })
}
