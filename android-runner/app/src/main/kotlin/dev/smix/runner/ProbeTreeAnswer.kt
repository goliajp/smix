package dev.smix.runner

import org.json.JSONObject

/// What `/probe/tree` answers about `app`: a status and either the probe's
/// roots (200, wrapped by the caller with the screen's size) or a refusal
/// that says why there is no tree.
///
/// `tree` asks the probe and returns what it said, null when it said
/// nothing, and throws when it could not be asked; IllegalArgumentException
/// is what an app with no probe throws. An exception can also come from the
/// app through the binder, its message written by the app's code and able to
/// quote the screen, so no message but [noProvider] is passed on.
object ProbeTreeAnswer {
    fun answer(app: String?, tree: () -> ProbeTree?): Pair<Int, String> {
        if (app.isNullOrEmpty()) {
            return 404 to refusal(
                "no app",
                "no app was named and no application window holds the focus; " +
                    "ask /probe/tree?app=<applicationId>",
            )
        }
        val said = try {
            tree()
        } catch (e: IllegalArgumentException) {
            val why = if (e.message == noProvider(app)) " (${e.message})" else ""
            return 404 to refusal("no probe", "$app carries no smix probe$why")
        } catch (e: Exception) {
            return 500 to refusal("probe failed", "asking $app's probe for its tree threw ${e.javaClass.name}")
        }
        said?.roots?.let { return 200 to it }
        val why = said?.refused?.let { ": $it" }.orEmpty()
        return 503 to refusal("no tree", "$app's probe answered without a tree$why")
    }

    /// What asking an app that declares no probe is refused with.
    fun noProvider(app: String): String = "Unknown authority $app.smixprobe"

    private fun refusal(error: String, why: String): String =
        JSONObject().put("error", error).put("why", why).toString()
}
