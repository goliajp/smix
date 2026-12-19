package dev.smix.fixture

import android.app.Activity
import android.content.Context
import android.graphics.Color
import android.graphics.Rect
import android.os.Bundle
import android.text.Editable
import android.text.TextWatcher
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/// Two text fields that share the id `twin_field`, told apart by their
/// place alone. The second refuses the focus, so a tap on it leaves the
/// focus where it was. `twin_low` moves the pair below the line the
/// keyboard comes up to, in a scroll view that the keyboard makes shorter,
/// so the focused one scrolls above it. `twin_mirror_a` and
/// `twin_mirror_b` show what each holds.
///
/// Below them a frame that takes no text, `twin_frame` described as
/// "framed row", and its input, which has no name and is drawn over the
/// frame's middle without being inside it in the tree. A second input has the
/// frame's id. It is clear of the frame's box, so what tells the two apart is
/// the name. `twin_deaf` makes the frame's input refuse the focus;
/// `twin_mirror_framed` and `twin_mirror_other` show what each holds.
///
/// With `twin_deaf` on, a field lies where a tap of the frame goes. An older
/// runner refuses a fill there too, so a refusal does not show that the runner
/// is this version's.
class TwinFieldsActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val mirrorA = TextView(this).apply { id = R.id.twin_mirror_a }
        val mirrorB = TextView(this).apply { id = R.id.twin_mirror_b }
        val first = EditText(this)
        val second = DeafEditText(this).apply { deaf = true }
        twin(first, R.id.twin_field, "twin-a-zq", mirrorA)
        twin(second, R.id.twin_field, "twin-b-zq", mirrorB)
        val mirrorFramed = TextView(this).apply { id = R.id.twin_mirror_framed }
        val mirrorOther = TextView(this).apply { id = R.id.twin_mirror_other }
        val framed = DeafEditText(this)
        val other = EditText(this)
        twin(framed, View.NO_ID, "twin-c-zq", mirrorFramed)
        twin(other, R.id.twin_frame, "twin-d-zq", mirrorOther)
        val deaf = Button(this).apply {
            id = R.id.twin_deaf
            text = "deaf off"
            isAllCaps = false
            setOnClickListener {
                framed.deaf = !framed.deaf
                text = if (framed.deaf) "deaf on" else "deaf off"
            }
        }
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
            addView(framedRow(framed))
            addView(other)
            addView(mirrorFramed)
            addView(mirrorOther)
            addView(deaf)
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

    private fun framedRow(input: EditText): FrameLayout {
        val full = ViewGroup.LayoutParams.MATCH_PARENT
        val inset = (8 * resources.displayMetrics.density).toInt()
        val frame = View(this).apply {
            id = R.id.twin_frame
            contentDescription = "framed row"
            setBackgroundColor(Color.LTGRAY)
        }
        return FrameLayout(this).apply {
            addView(frame, FrameLayout.LayoutParams(full, full))
            addView(
                input,
                FrameLayout.LayoutParams(full, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                    setMargins(inset, inset, inset, inset)
                },
            )
        }
    }

    private fun twin(field: EditText, name: Int, start: String, mirror: TextView) {
        field.id = name
        // the same id on two: one's saved text would be restored into the other
        field.isSaveEnabled = false
        field.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
            override fun afterTextChanged(s: Editable) { mirror.text = s.toString() }
        })
        field.setText(start)
    }
}

/// Refuses the focus while [deaf].
private class DeafEditText(context: Context) : EditText(context) {
    var deaf = false

    override fun requestFocus(direction: Int, previouslyFocusedRect: Rect?): Boolean =
        !deaf && super.requestFocus(direction, previouslyFocusedRect)
}
