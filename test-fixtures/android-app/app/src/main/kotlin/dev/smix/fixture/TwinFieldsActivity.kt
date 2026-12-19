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
/// Below them two groups. Each is a frame that takes no text, the frame's
/// input, which has no name and is beside the frame in the tree, and a second
/// input with the frame's id, clear of the frame. The input of `twin_bare`
/// ("bare row") is not under the frame's centre, so a tap there leaves the
/// focus where it was; that of `twin_frame` ("framed row") is.
/// `twin_mirror_bare_own`, `twin_mirror_bare_other`, `twin_mirror_frame_own`
/// and `twin_mirror_frame_other` show what the four hold. An older runner
/// keeps the focused field when no field is at the place of the tap: with the
/// focus in the second input of `twin_bare`, it still writes a fill of that
/// frame there.
class TwinFieldsActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val mirrorA = TextView(this).apply { id = R.id.twin_mirror_a }
        val mirrorB = TextView(this).apply { id = R.id.twin_mirror_b }
        val first = EditText(this)
        val second = NoFocusEditText(this)
        twin(first, R.id.twin_field, "twin-a-zq", mirrorA)
        twin(second, R.id.twin_field, "twin-b-zq", mirrorB)
        val mirrors = listOf(
            R.id.twin_mirror_bare_own,
            R.id.twin_mirror_bare_other,
            R.id.twin_mirror_frame_own,
            R.id.twin_mirror_frame_other,
        ).map { TextView(this).apply { id = it } }
        val bare = EditText(this)
        val bareOther = EditText(this)
        val framed = EditText(this)
        val framedOther = EditText(this)
        twin(bare, View.NO_ID, "twin-c-zq", mirrors[0])
        twin(bareOther, R.id.twin_bare, "twin-d-zq", mirrors[1])
        twin(framed, View.NO_ID, "twin-e-zq", mirrors[2])
        twin(framedOther, R.id.twin_frame, "twin-f-zq", mirrors[3])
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
            addView(sideBySide(mirrors))
            addView(frameRow(R.id.twin_bare, "bare row", bare, 0.3f))
            addView(bareOther, apart())
            addView(frameRow(R.id.twin_frame, "framed row", framed, 0.9f))
            addView(framedOther, apart())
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

    /// so that the groups stay above the keyboard
    private fun sideBySide(mirrors: List<TextView>) = LinearLayout(this).apply {
        mirrors.forEach { addView(it, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)) }
    }

    private fun apart() = LinearLayout.LayoutParams(
        ViewGroup.LayoutParams.MATCH_PARENT,
        ViewGroup.LayoutParams.WRAP_CONTENT,
    ).apply { setMargins(0, inset(), 0, inset()) }

    private fun inset() = (8 * resources.displayMetrics.density).toInt()

    /// The frame with its input drawn over its leading part.
    private fun frameRow(name: Int, words: String, input: EditText, shareOfWidth: Float): FrameLayout {
        val full = ViewGroup.LayoutParams.MATCH_PARENT
        val rest = (resources.displayMetrics.widthPixels * (1 - shareOfWidth)).toInt() - inset()
        val frame = View(this).apply {
            id = name
            contentDescription = words
            setBackgroundColor(Color.LTGRAY)
        }
        return FrameLayout(this).apply {
            addView(frame, FrameLayout.LayoutParams(full, full))
            // full width less a margin: inside a scroll view the row measures its full-size children
            // again, which gives the frame a height, only when there are two of them
            addView(
                input,
                FrameLayout.LayoutParams(full, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
                    setMargins(inset(), inset(), rest, inset())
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

private class NoFocusEditText(context: Context) : EditText(context) {
    override fun requestFocus(direction: Int, previouslyFocusedRect: Rect?): Boolean = false
}
