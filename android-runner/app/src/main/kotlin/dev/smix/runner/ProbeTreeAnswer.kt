package dev.smix.runner

import org.json.JSONObject

/// What `/probe/tree` answers about `app`: a status and either the probe's
/// roots (200, wrapped by the caller with the screen's size) or a refusal
/// that says why there is no tree.
///
/// `tree` asks the probe, and throws when it could not be asked. What it
/// throws can come from the app's code in an older probe, with a message
/// that quotes the screen, so only its class is told.
object ProbeTreeAnswer {
    fun answer(app: String?, tree: () -> ProbeTree): Pair<Int, String> {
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
            return 404 to threw(app, e)
        } catch (e: Exception) {
            return 500 to threw(app, e)
        }
        return when (said) {
            ProbeTree.NoProbe ->
                404 to refusal("no probe", "$app carries no smix probe (Unknown authority $app.smixprobe)")
            is ProbeTree.Roots -> 200 to said.json
            is ProbeTree.Refused -> 503 to refusal("no tree", said.why)
        }
    }

    private fun threw(app: String, e: Exception): String =
        refusal("probe failed", "asking $app's probe for its tree threw ${e.javaClass.name}")

    private fun refusal(error: String, why: String): String =
        JSONObject().put("error", error).put("why", why).toString()
}
