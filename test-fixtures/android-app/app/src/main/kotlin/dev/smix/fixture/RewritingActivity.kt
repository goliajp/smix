package dev.smix.fixture

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.InputFilter
import android.text.TextWatcher
import android.view.Gravity
import android.view.ViewGroup
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView

/// Fields that do not keep what was typed the way it was typed, a field
/// that takes the focus back as soon as it loses it, the rows of
/// [NoFocusRows], and a button the keyboard covers.
///
/// `fixture_rw_upper` turns its text into capitals on every change.
/// `fixture_rw_delayed` applies each change `d` ms late; `fixture_rw_delay_next`
/// steps `d` through 0, 50, 100, 200, 400 and 800 (0 applies at once) and
/// `fixture_rw_delay` names it. `fixture_rw_hold` puts `zq-held` back in
/// the late field (not the start of anything a check types) and
/// `fixture_rw_empty` empties it, both at once. `fixture_rw_covered` sits at
/// the bottom of a window the keyboard is laid over, not resized for, and
/// `fixture_rw_covered_taps` counts what it received.
class RewritingActivity : Activity() {
    private val main = Handler(Looper.getMainLooper())
    private var delayMs = 0L
    private var applying = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val upper = EditText(this).apply {
            id = R.id.fixture_rw_upper
            hint = "capitals"
        }
        upper.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
            override fun afterTextChanged(s: Editable) {
                val capitals = s.toString().uppercase()
                if (s.toString() != capitals) s.replace(0, s.length, capitals)
            }
        })
        val delay = TextView(this).apply { id = R.id.fixture_rw_delay }
        val delayed = EditText(this).apply {
            id = R.id.fixture_rw_delayed
            hint = "late"
        }
        delayed.filters = arrayOf(InputFilter { source, start, end, dest, dstart, dend ->
            if (applying || delayMs == 0L) return@InputFilter null
            val change = source.subSequence(start, end).toString()
            main.postDelayed({ applyLate(delayed, dstart, dend, change) }, delayMs)
            dest.subSequence(dstart, dend)
        })
        setNow(delayed, "zq-held")
        showDelay(delay)
        val steps = listOf(0L, 50L, 100L, 200L, 400L, 800L)
        val next = button(R.id.fixture_rw_delay_next, "next delay") {
            delayMs = steps[(steps.indexOf(delayMs) + 1) % steps.size]
            showDelay(delay)
        }
        val hold = button(R.id.fixture_rw_hold, "hold") { setNow(delayed, "zq-held") }
        val empty = button(R.id.fixture_rw_empty, "empty") { setNow(delayed, "") }

        val refocus = EditText(this).apply {
            id = R.id.fixture_rw_refocus
            hint = "takes the focus back"
        }
        refocus.setOnFocusChangeListener { v, has ->
            if (!has) {
                main.post {
                    v.requestFocus()
                    getSystemService(InputMethodManager::class.java).showSoftInput(v, 0)
                }
            }
        }

        var taps = 0
        val covered = TextView(this).apply {
            id = R.id.fixture_rw_covered_taps
            text = "covered taps 0"
        }
        val coveredButton = button(R.id.fixture_rw_covered, "covered") {
            taps += 1
            covered.text = "covered taps $taps"
        }

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(TextView(this@RewritingActivity).apply { text = "rewriting screen" })
            addView(upper)
            addView(delay)
            addView(delayed)
            addView(
                LinearLayout(this@RewritingActivity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    addView(next)
                    addView(hold)
                    addView(empty)
                },
            )
            addView(refocus)
            addView(covered)
            NoFocusRows(this@RewritingActivity, other = delayed) { setNow(delayed, "zq-held") }.addTo(this)
            addView(
                LinearLayout(this@RewritingActivity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    addView(opens(R.id.fixture_rw_open_press, "press", PressActivity::class.java))
                    addView(opens(R.id.fixture_rw_open_moving, "moving form", MovingFormActivity::class.java))
                    addView(opens(R.id.fixture_rw_open_twins, "twin fields", TwinFieldsActivity::class.java))
                },
            )
            // takes the room between, so the button is at the bottom edge
            addView(LinearLayout(this@RewritingActivity), LinearLayout.LayoutParams(0, 0, 1f))
            addView(coveredButton, LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            ).apply { gravity = Gravity.BOTTOM })
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }
        setContentView(root)
    }

    private fun button(id: Int, words: String, action: () -> Unit) = Button(this).apply {
        this.id = id
        text = words
        setOnClickListener { action() }
    }

    private fun opens(id: Int, words: String, screen: Class<out Activity>) =
        button(id, words) { startActivity(Intent(this, screen)) }

    private fun showDelay(label: TextView) {
        label.text = "delay $delayMs ms"
    }

    private fun setNow(field: EditText, text: String) {
        applying = true
        field.setText(text)
        applying = false
    }

    // a change queued against text that has since grown or shrunk lands where it still fits
    private fun applyLate(field: EditText, from: Int, to: Int, change: String) {
        val now = field.text
        val start = minOf(from, now.length)
        applying = true
        now.replace(start, minOf(maxOf(to, start), now.length), change)
        applying = false
    }
}
