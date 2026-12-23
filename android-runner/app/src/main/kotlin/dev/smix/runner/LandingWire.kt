package dev.smix.runner

import org.json.JSONArray
import org.json.JSONObject

/// What the touch was delivered to, in the shape the iOS runner uses,
/// plus `complete`: this chain lists every element under the point,
/// named or not, so an element's absence from it is evidence of a
/// miss. The iOS chain lists named elements only, and there absence
/// proves nothing.
///
/// `reader` says which tree the chain was read from. A reader that could
/// not be read gives no chain at all, `complete: false`, and why in
/// `readerError` — never the other reader's chain in its place.
///
/// `uncertain` says why the chain may not be where the touch went: a View
/// whose own code decides was taken to keep it. `several` has a list for
/// each View that draws more than one element at the point itself.
internal fun JSONObject.withChain(landing: HitChain.Reading): JSONObject {
    val chain = when (landing) {
        is HitChain.Reading.Read -> landing.chain
        is HitChain.Reading.Unreadable ->
            return put("chain", JSONArray()).put("complete", false).put("readerError", landing.why)
    }
    put("chain", entries(chain)).put("complete", true).put("reader", landing.reader.wire)
    landing.uncertain?.let { put("uncertain", it) }
    if (landing.several.isNotEmpty()) put("several", JSONArray(landing.several.map(::drawn)))
    return this
}

private fun entries(of: List<HitChain.Entry>): JSONArray {
    val arr = JSONArray()
    for (e in of) {
        arr.put(
            JSONObject()
                .put("identifier", e.id)
                .put("label", e.label)
                .put("frame", frame(e.bounds)),
        )
    }
    return arr
}

private fun drawn(of: List<SeveralDrawn.Element>): JSONArray = JSONArray(
    of.map {
        JSONObject().put("identifier", it.id).put("label", it.label).put("text", it.text).put("frame", frame(it.bounds))
    },
)

private fun frame(b: HitChain.Box): JSONObject =
    JSONObject().put("x", b.left).put("y", b.top).put("w", b.right - b.left).put("h", b.bottom - b.top)
