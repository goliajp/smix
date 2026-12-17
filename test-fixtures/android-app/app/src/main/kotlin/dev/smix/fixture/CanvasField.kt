package dev.smix.fixture

import android.content.Context
import android.text.InputType
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection

/// A view that takes typed text and shows none of it to accessibility, as
/// an editor drawn on a canvas does: it has the focus and an input
/// connection, and its node has no text and is not editable.
class CanvasField(context: Context, private val changed: (CanvasField) -> Unit) : View(context) {
    var held = ""
        private set
    var deletes = 0
        private set

    init {
        isFocusable = true
        isFocusableInTouchMode = true
    }

    fun hold(start: String) {
        held = start
        deletes = 0
        changed(this)
    }

    override fun onCheckIsTextEditor(): Boolean = true

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
        outAttrs.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        return object : BaseInputConnection(this, false) {
            override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
                insert(text?.toString() ?: "")
                return true
            }

            override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
                repeat(beforeLength) { delete() }
                return true
            }
        }
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (keyCode == KeyEvent.KEYCODE_DEL) {
            delete()
            return true
        }
        if (event.unicodeChar == 0) return super.onKeyDown(keyCode, event)
        insert(event.unicodeChar.toChar().toString())
        return true
    }

    private fun insert(added: String) {
        held += added
        changed(this)
    }

    private fun delete() {
        deletes += 1
        held = held.dropLast(1)
        changed(this)
    }
}
