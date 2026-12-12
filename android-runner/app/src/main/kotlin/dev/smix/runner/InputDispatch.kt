package dev.smix.runner

/// The `Input-Dispatch-Mode` header on `/input-text`: how the characters
/// are sent. Neither mode changes which field they go to; the host looks
/// for a named field and taps it before it asks for any typing.
///
/// `a11y`, the default, types with `input text` and sets on the field the
/// text `input text` cannot type. `key-events` sends the characters only
/// as `input text` key events and refuses what that cannot type, so an app
/// that listens for keys hears every character. A value this runner does
/// not know is refused: it was once not read at all, so the flag that
/// sends it changed nothing and no one was told.
object InputDispatch {
    enum class Mode(val wire: String) { A11Y("a11y"), KEY_EVENTS("key-events") }

    /// The mode a header asks for; no header is `a11y`; null for a value
    /// this runner does not know.
    fun parse(raw: String?): Mode? =
        if (raw.isNullOrEmpty()) Mode.A11Y else Mode.values().firstOrNull { it.wire == raw }

    /// The refusal of a value `parse` does not know, naming the ones it does.
    fun unknown(raw: String): String =
        "Input-Dispatch-Mode `$raw` is not a mode this runner has; send one of " +
            Mode.values().joinToString(", ") { "`${it.wire}`" } + ", or no header for `a11y`"

    /// Why a request cannot be done in `mode`, or null when it can.
    /// `setText` is the request to set the text on the field; `typable` is
    /// whether `input text` can type all of it.
    fun refusal(mode: Mode, setText: Boolean, typable: Boolean): String? = when {
        mode == Mode.A11Y -> null
        setText ->
            "input-text: the text was to be set on the field, and Input-Dispatch-Mode " +
                "`key-events` sends characters only as key events. Nothing was entered; " +
                "drop --force-key-events, or type the text instead of setting it."
        !typable ->
            "input-text: the text has characters `input text` cannot type, and " +
                "Input-Dispatch-Mode `key-events` sends characters only as key events, so " +
                "it is not set on the field instead. Nothing was entered; drop " +
                "--force-key-events to have such text set on the field."
        else -> null
    }
}
