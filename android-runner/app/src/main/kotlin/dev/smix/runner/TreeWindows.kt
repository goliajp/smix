package dev.smix.runner

import org.json.JSONArray
import org.json.JSONObject

/// One line per attached window, for answering "why is the app not
/// in the tree" without reading the runner's source.
///
/// Everything here comes from `AccessibilityWindowInfo` itself: the
/// type, whether it is the active/focused one, and whether a root
/// node could be retrieved. A window that is present but unreadable
/// and a window that is not attached at all are different problems
/// with the same symptom, and nothing else distinguishes them.
fun TreeWire.windowsJson(rows: JSONArray): JSONObject = JSONObject()
    .put("status", "ok")
    .put("count", rows.length())
    .put("windows", rows)

fun TreeWire.windowRowJson(
    index: Int,
    type: Int,
    layer: Int,
    active: Boolean,
    focused: Boolean,
    rootReadable: Boolean,
    packageName: String?,
    kind: String,
): JSONObject = JSONObject()
    .put("index", index)
    .put("type", type)
    .put("kind", kind)
    .put("layer", layer)
    .put("active", active)
    .put("focused", focused)
    .put("rootReadable", rootReadable)
    .put("package", packageName ?: JSONObject.NULL)
