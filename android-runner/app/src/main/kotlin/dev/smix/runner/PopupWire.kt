package dev.smix.runner

import org.json.JSONArray
import org.json.JSONObject

/// Pure JSON assembly for /system-popups + /system-popup-action.
/// The a11y-tree walking stays in PopupClassifier (androidTest).
object PopupWire {
    fun buttonId(shortId: String, label: String): String =
        shortId.takeIf { it.isNotEmpty() } ?: label.lowercase()

    fun buttonRole(id: String, label: String): String = when {
        id.contains("cancel", ignoreCase = true) -> "cancel"
        id.contains("destruct", ignoreCase = true) ||
            label.equals("Delete", ignoreCase = true) -> "destructive"
        else -> "default"
    }

    // Known wire mismatch, kept byte-identical during extraction: the
    // `dangerous` is the key both the Rust SystemPopupButton struct and
    // the iOS runner use; this emitted `destructive` for as long as the
    // route existed, so the flag was silently dropped by every client.
    fun buttonEntry(id: String, label: String, role: String): JSONObject = JSONObject()
        .put("id", id)
        .put("label", label)
        .put("role", role)
        .put("dangerous", role == "destructive")

    fun popupEntry(
        id: String,
        source: String,
        title: String?,
        body: String?,
        buttons: JSONArray,
    ): JSONObject = JSONObject()
        .put("id", id)
        .put("type", "alert")
        .put("source", source)
        .put("title", title ?: "")
        .put("body", body ?: "")
        .put("buttons", buttons)
}
