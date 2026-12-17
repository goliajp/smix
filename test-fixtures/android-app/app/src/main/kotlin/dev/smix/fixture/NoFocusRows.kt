package dev.smix.fixture

import android.app.Activity
import android.graphics.Color
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView

/// Rows of things a fill can name that are no ordinary text field: a button
/// that gives a [CanvasField] the focus, a button that becomes a focused
/// field at its own place, and one that goes away while [other] takes the
/// focus. `fixture_rw_reset` puts all of them back and calls [onReset].
class NoFocusRows(private val host: Activity, private val other: EditText, private val onReset: () -> Unit) {
    private val mirror = TextView(host).apply { id = R.id.fixture_rw_canvas_mirror }
    private val deletes = TextView(host).apply { id = R.id.fixture_rw_canvas_deletes }
    private val canvas = CanvasField(host) {
        mirror.text = it.held
        deletes.text = "deletes ${it.deletes}"
    }.apply {
        id = R.id.fixture_rw_canvas
        setBackgroundColor(Color.LTGRAY)
    }
    private val buttons = LinearLayout(host)

    fun addTo(column: LinearLayout) {
        val density = host.resources.displayMetrics.density
        column.addView(canvas, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, (24 * density).toInt()))
        column.addView(LinearLayout(host).apply {
            addView(mirror, share())
            addView(deletes, share())
        })
        column.addView(buttons)
        reset()
    }

    private fun reset() {
        host.currentFocus?.clearFocus()
        host.getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(buttons.windowToken, 0)
        canvas.hold("cv-old-zq")
        buttons.removeAllViews()
        buttons.addView(button(R.id.fixture_rw_canvas_open, "canvas") { focus(canvas) }, share())
        buttons.addView(button(R.id.fixture_rw_swap, "swap") { swapIn(it) }, share())
        buttons.addView(button(R.id.fixture_rw_vanish, "vanish") { vanish(it) }, share())
        buttons.addView(
            button(R.id.fixture_rw_reset, "reset") {
                reset()
                onReset()
            },
            share(),
        )
    }

    private fun swapIn(button: View) {
        val at = buttons.indexOfChild(button)
        buttons.removeViewAt(at)
        val field = EditText(host).apply { id = R.id.fixture_rw_swapped }
        buttons.addView(field, at, share())
        focus(field)
    }

    private fun vanish(button: View) {
        buttons.removeView(button)
        focus(other)
    }

    private fun focus(view: View) {
        view.requestFocus()
        host.getSystemService(InputMethodManager::class.java).showSoftInput(view, 0)
    }

    private fun share() = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)

    private fun button(id: Int, words: String, action: (View) -> Unit) = Button(host).apply {
        this.id = id
        text = words
        setOnClickListener(action)
    }
}
