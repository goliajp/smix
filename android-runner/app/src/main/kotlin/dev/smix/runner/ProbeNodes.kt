package dev.smix.runner

import org.json.JSONArray
import org.json.JSONObject

/// The probe's roots as chain nodes: named by the test tag, or a hosted
/// View's resource id, and its description; placed where they show. A
/// node the layout put off screen has an empty visible rectangle, and is
/// under no point.
fun HitChain.nodesFromProbe(roots: JSONArray): List<HitChain.Node> =
    (0 until roots.length()).map { node(roots.getJSONObject(it)) }

private fun node(o: JSONObject): HitChain.Node {
    val b = (o.optJSONArray("visibleBounds") ?: o.getJSONArray("bounds"))
    val kids = o.optJSONArray("children") ?: JSONArray()
    val view = o.has("className")
    return HitChain.Node(
        id = o.optString("testTag").ifEmpty { o.optString("resourceId") },
        label = o.optString("contentDescription"),
        text = o.optString("text"),
        bounds = HitChain.Box(b.getInt(0), b.getInt(1), b.getInt(2), b.getInt(3)),
        children = HitChain.nodesFromProbe(kids),
        touch = touchOf(o, view),
        // a provider may place a part outside the group it lists it in
        clips = view && !o.optBoolean("virtual"),
        virtual = o.optBoolean("virtual"),
    )
}

/// The probe's own reading when it gives one; a probe older than it
/// is read as before — a hosted View takes a touch, and a Compose node
/// does when its semantics act on one.
private fun touchOf(o: JSONObject, view: Boolean): HitChain.Touch = when (o.optString("touch")) {
    "takes" -> HitChain.Touch.TAKES
    "through" -> HitChain.Touch.THROUGH
    "maybe" -> HitChain.Touch.MAYBE
    else -> {
        val actions = o.optJSONArray("actions")
        val acts = actions != null && (0 until actions.length()).any { actions.optString(it) in TOUCH_ACTIONS }
        if (actions == null || view || acts) HitChain.Touch.TAKES else HitChain.Touch.THROUGH
    }
}

/// Semantics actions that mean a node acts on a touch at it, for a
/// probe that does not say.
private val TOUCH_ACTIONS = setOf(
    "OnClick", "OnLongClick", "ScrollBy", "ScrollByOffset", "ScrollToIndex",
    "SetProgress", "SetText", "Dismiss", "Expand", "Collapse",
)
