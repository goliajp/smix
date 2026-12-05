package dev.smix.runner

import org.json.JSONArray
import org.json.JSONObject
import org.xmlpull.v1.XmlPullParser
import org.xmlpull.v1.XmlPullParserFactory
import java.io.ByteArrayInputStream

/// Parse UiAutomator2 dumpWindowHierarchy XML → smix A11yNode JSON.
///
/// Mapping (Android XML attribute → A11yNode JSON field):
/// - class                → rawType
/// - (derived from class) → role (Button/TextField/Image/Switch/CheckBox/StaticText etc.)
/// - resource-id          → identifier (last segment after ":id/" if prefixed)
/// - content-desc         → label
/// - text                 → text
/// - bounds="[x1,y1][x2,y2]" → bounds: {x: x1, y: y1, w: x2-x1, h: y2-y1}
/// - enabled              → enabled
/// - selected             → selected
/// - focused              → hasFocus
/// - visible-to-user      → visible (else derived from bounds non-empty)
/// - children             → children (recursive)
object TreeXmlParser {
    private val BOUNDS_RX = Regex("""\[(-?\d+),(-?\d+)\]\[(-?\d+),(-?\d+)\]""")

    fun parse(xml: ByteArray): JSONObject {
        val factory = XmlPullParserFactory.newInstance()
        factory.isNamespaceAware = false
        val parser = factory.newPullParser()
        parser.setInput(ByteArrayInputStream(xml), "UTF-8")

        var event = parser.eventType
        val stack = ArrayDeque<JSONObject>()
        var root: JSONObject? = null

        while (event != XmlPullParser.END_DOCUMENT) {
            when (event) {
                XmlPullParser.START_TAG -> {
                    if (parser.name == "hierarchy") {
                        // Root <hierarchy rotation="N"> wraps the top-level node.
                        // Skip; the next <node ...> is the real root.
                    } else if (parser.name == "node") {
                        val obj = JSONObject()
                        val cls = parser.getAttributeValue(null, "class") ?: ""
                        obj.put("rawType", cls)
                        TreeWire.deriveRole(cls)?.let { obj.put("role", it) }

                        parser.getAttributeValue(null, "resource-id")
                            ?.takeIf { it.isNotEmpty() }
                            ?.let { obj.put("identifier", TreeWire.shortResourceId(it)) }
                        parser.getAttributeValue(null, "content-desc")
                            ?.takeIf { it.isNotEmpty() }
                            ?.let { obj.put("label", it) }
                        parser.getAttributeValue(null, "text")
                            ?.takeIf { it.isNotEmpty() }
                            ?.let { obj.put("text", it) }

                        val boundsStr = parser.getAttributeValue(null, "bounds") ?: ""
                        obj.put("bounds", parseBounds(boundsStr))

                        obj.put("enabled", parser.getAttributeValue(null, "enabled") == "true")
                        obj.put("selected", parser.getAttributeValue(null, "selected") == "true")
                        obj.put("hasFocus", parser.getAttributeValue(null, "focused") == "true")

                        // visible: prefer visible-to-user when present, else
                        // derive from bounds (non-zero w/h).
                        val visibleAttr = parser.getAttributeValue(null, "visible-to-user")
                        val visible = when {
                            visibleAttr == "true" -> true
                            visibleAttr == "false" -> false
                            else -> {
                                val b = obj.getJSONObject("bounds")
                                b.optDouble("w", 0.0) > 0 && b.optDouble("h", 0.0) > 0
                            }
                        }
                        obj.put("visible", visible)

                        obj.put("children", JSONArray())

                        if (stack.isEmpty()) {
                            root = obj
                        } else {
                            stack.last().getJSONArray("children").put(obj)
                        }
                        stack.addLast(obj)
                    }
                }
                XmlPullParser.END_TAG -> {
                    if (parser.name == "node") {
                        stack.removeLast()
                    }
                }
            }
            event = parser.next()
        }
        // If no <node> seen (empty hierarchy / weird state), emit a minimal
        // placeholder root so /tree always returns a valid A11yNode shape.
        return root ?: JSONObject()
            .put("rawType", "android.view.View")
            .put("bounds", JSONObject().put("x", 0).put("y", 0).put("w", 0).put("h", 0))
            .put("enabled", false)
            .put("selected", false)
            .put("hasFocus", false)
            .put("visible", false)
            .put("children", JSONArray())
    }

    private fun parseBounds(s: String): JSONObject {
        val m = BOUNDS_RX.find(s)
        if (m != null) {
            val (x1, y1, x2, y2) = m.destructured
            val ix1 = x1.toInt(); val iy1 = y1.toInt()
            val ix2 = x2.toInt(); val iy2 = y2.toInt()
            return JSONObject()
                .put("x", ix1)
                .put("y", iy1)
                .put("w", (ix2 - ix1).coerceAtLeast(0))
                .put("h", (iy2 - iy1).coerceAtLeast(0))
        }
        return JSONObject().put("x", 0).put("y", 0).put("w", 0).put("h", 0)
    }
}
