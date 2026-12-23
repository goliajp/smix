package dev.smix.runner

import org.json.JSONArray
import org.json.JSONObject

/** A JSON value with its keys sorted, so two bodies compare by value and not by key order. */
fun canonical(v: Any?): Any? = when (v) {
    is JSONObject -> v.keys().asSequence().toSortedSet().associateWith { canonical(v.get(it)) }
    is JSONArray -> (0 until v.length()).map { canonical(v.get(it)) }
    is Number -> v.toLong().takeIf { it.toDouble() == v.toDouble() } ?: v.toDouble()
    else -> v
}

fun sameJson(a: String, b: String): Boolean = canonical(JSONObject(a)) == canonical(JSONObject(b))
