package dev.smix.fixture

import android.app.Activity
import android.content.Context
import android.graphics.Rect
import android.os.Bundle
import android.text.Editable
import android.text.TextWatcher
import android.view.ViewGroup
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/// Two text fields that share the id `twin_field`, told apart by their
/// place alone. The second refuses the focus, so a tap on it leaves the
/// focus where it was. `twin_low` moves the pair below the line the
/// keyboard comes up to, in a scroll view that the keyboard makes shorter,
/// so the focused one scrolls above it. `twin_mirror_a` and
/// `twin_mirror_b` show what each holds.
class TwinFieldsActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val mirrorA = TextView(this).apply { id = R.id.twin_mirror_a }
        val mirrorB = TextView(this).apply { id = R.id.twin_mirror_b }
        val first = EditText(this)
        val second = NoFocusEditText(this)
        twin(first, "twin-a-zq", mirrorA)
        twin(second, "twin-b-zq", mirrorB)
        val spacer = LinearLayout(this)
        val low = Button(this).apply {
            id = R.id.twin_low
            text = "low"
            setOnClickListener {
                val room = resources.displayMetrics.heightPixels * 6 / 10
                spacer.layoutParams = LinearLayout.LayoutParams(0, room)
            }
        }
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            // takes the focus the window gives on entry, so no field has it
            isFocusableInTouchMode = true
            addView(spacer, LinearLayout.LayoutParams(0, 0))
            addView(first)
            addView(second)
        }
        setContentView(
            LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                // pads for the bars and, in a window that resizes, for the keyboard
                fitsSystemWindows = true
                addView(mirrorA)
                addView(mirrorB)
                addView(low)
                addView(
                    ScrollView(this@TwinFieldsActivity).apply { addView(column) },
                    LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f),
                )
            },
        )
    }

    private fun twin(field: EditText, start: String, mirror: TextView) {
        field.id = R.id.twin_field
        // the same id on both: one's saved text would be restored into the other
        field.isSaveEnabled = false
        field.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
            override fun afterTextChanged(s: Editable) { mirror.text = s.toString() }
        })
        field.setText(start)
    }
}

private class NoFocusEditText(context: Context) : EditText(context) {
    override fun requestFocus(direction: Int, previouslyFocusedRect: Rect?): Boolean = false
}
