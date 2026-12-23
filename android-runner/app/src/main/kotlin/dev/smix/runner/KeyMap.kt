package dev.smix.runner

/// Map smix KeyName camelCase (per `smix_input::KeyName` serde rename) →
/// Android KeyEvent.KEYCODE_*. Returns null when no clean mapping.
///
/// Literal keycodes instead of android.view.KeyEvent constants keep this
/// file android.*-free; KeyMapTest cross-checks every literal against the
/// real KeyEvent constants.
object KeyMap {
    // KeyEvent.META_CTRL_ON or META_CTRL_LEFT_ON: a held left Ctrl
    const val CTRL = 0x1000 or 0x2000

    // KeyEvent.KEYCODE_A: with [CTRL], select all
    const val A = 29

    // KeyEvent.KEYCODE_DEL: deletes backwards, or what is selected
    const val DEL = 67

    fun androidKeyCode(name: String): Int? = when (name) {
        "return" -> 66 // KeyEvent.KEYCODE_ENTER
        "delete" -> DEL // KeyEvent.KEYCODE_DEL
        "tab" -> 61 // KeyEvent.KEYCODE_TAB
        "space" -> 62 // KeyEvent.KEYCODE_SPACE
        "escape" -> 111 // KeyEvent.KEYCODE_ESCAPE
        "arrowUp" -> 19 // KeyEvent.KEYCODE_DPAD_UP
        "arrowDown" -> 20 // KeyEvent.KEYCODE_DPAD_DOWN
        "arrowLeft" -> 21 // KeyEvent.KEYCODE_DPAD_LEFT
        "arrowRight" -> 22 // KeyEvent.KEYCODE_DPAD_RIGHT
        "home" -> 3 // KeyEvent.KEYCODE_HOME
        "lock" -> 26 // KeyEvent.KEYCODE_POWER
        "volumeUp" -> 24 // KeyEvent.KEYCODE_VOLUME_UP
        "volumeDown" -> 25 // KeyEvent.KEYCODE_VOLUME_DOWN
        else -> null
    }
}
