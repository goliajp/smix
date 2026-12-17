package dev.smix.fixture

import android.app.Activity
import android.os.Bundle
import android.text.Editable
import android.text.TextWatcher
import android.view.ViewGroup
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/// Three text fields below the line the keyboard comes up to, in a scroll
/// view that the keyboard makes shorter, so the focused field scrolls above
/// it. The middle one has no id, no hint, no content description and starts
/// empty: what tells it apart is its place, and that place changes when it
/// takes the focus. `fixture_mv_mirror` shows its text.
class MovingFormActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val mirror = TextView(this).apply { id = R.id.fixture_mv_mirror }
        val above = EditText(this).apply {
            id = R.id.fixture_mv_above
            setText("up-keep-zq")
        }
        val middle = EditText(this)
        middle.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
            override fun afterTextChanged(s: Editable) { mirror.text = "middle: $s" }
        })
        mirror.text = "middle: "
        val below = EditText(this).apply {
            id = R.id.fixture_mv_below
            setText("dn-keep-zq")
        }
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            // takes the focus the window gives on entry, so no field has it
            isFocusableInTouchMode = true
            // the fields start where a phone's keyboard already covers the screen
            val room = resources.displayMetrics.heightPixels * 6 / 10
            addView(LinearLayout(this@MovingFormActivity), LinearLayout.LayoutParams(0, room))
            for (field in listOf(above, middle, below)) addView(field)
        }
        setContentView(
            LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                // pads for the bars and, in a window that resizes, for the keyboard
                fitsSystemWindows = true
                addView(mirror)
                addView(
                    ScrollView(this@MovingFormActivity).apply { addView(column) },
                    LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f),
                )
            },
        )
    }
}
