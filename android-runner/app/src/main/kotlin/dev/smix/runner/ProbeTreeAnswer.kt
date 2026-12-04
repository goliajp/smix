package dev.smix.runner

import org.json.JSONObject

/// What `/probe/tree` answers about `app`: a status and either the probe's
/// roots (200, wrapped by the caller with the screen's size) or a refusal
/// that says why there is no tree.
///
/// `tree` asks the probe and returns its `tree` string, null when the
/// probe answered without one, and throws when it could not be asked;
/// IllegalArgumentException is what an app with no probe throws.
object ProbeTreeAnswer {
    fun answer(app: String?, tree: () -> String?): Pair<Int, String> {
        if (app.isNullOrEmpty()) {
            return 404 to refusal(
                "no app",
                "no app was named and no application window holds the focus; " +
                    "ask /probe/tree?app=<applicationId>",
            )
        }
        val roots = try {
            tree()
        } catch (e: IllegalArgumentException) {
            return 404 to refusal("no probe", "$app carries no smix probe (${e.message})")
        } catch (e: Exception) {
            val threw = "${e.javaClass.name}: ${e.message}"
            return 500 to refusal("probe failed", "asking $app's probe for its tree threw $threw")
        }
        return if (roots == null) {
            503 to refusal("no tree", "$app's probe answered without a tree")
        } else {
            200 to roots
        }
    }

    private fun refusal(error: String, why: String): String =
        JSONObject().put("error", error).put("why", why).toString()
}
