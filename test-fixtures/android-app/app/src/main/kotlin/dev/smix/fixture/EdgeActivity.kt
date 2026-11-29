package dev.smix.fixture

import android.app.Activity
import android.os.Bundle
import android.view.Gravity
import android.widget.Button
import android.widget.FrameLayout
import android.widget.TextView

/// A button that sticks out past the screen's right edge, placed there with
/// `translationX` as a consumer's floating button docks itself: its whole
/// frame is wider than the part that shows. `edge_count` counts its clicks,
/// so a tap by id that never reaches it shows as a count that stays 0.
/// `edge_inset` brings it back on screen but for its last few pixels, the
/// button's other resting place. `edge_wake` brings it wholly on screen
/// and docks it again two seconds later, as the consumer's button docks
/// itself when idle.
class EdgeActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        var clicks = 0
        val size = (68 * resources.displayMetrics.density).toInt()
        val count = TextView(this).apply {
            id = R.id.edge_count
            text = "edge 0"
        }
        val button = Button(this).apply {
            id = R.id.edge_button
            text = "M"
            setOnClickListener { clicks++; count.text = "edge $clicks" }
            // most of it past the edge, as the docked button is
            translationX = size * 0.44f
        }
        val inset = Button(this).apply {
            id = R.id.edge_inset
            text = "inset"
            setOnClickListener { button.translationX = size * 0.02f }
        }
        val dock = Runnable { button.translationX = size * 0.44f }
        val wake = Button(this).apply {
            id = R.id.edge_wake
            text = "wake"
            setOnClickListener {
                button.translationX = 0f
                button.removeCallbacks(dock)
                button.postDelayed(dock, 2000)
            }
        }
        setContentView(
            FrameLayout(this).apply {
                addView(count, FrameLayout.LayoutParams(-2, -2, Gravity.TOP or Gravity.START).apply { topMargin = 200 })
                addView(button, FrameLayout.LayoutParams(size, size, Gravity.CENTER_VERTICAL or Gravity.END))
                addView(inset, FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.START).apply { bottomMargin = 200 })
                addView(wake, FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.END).apply { bottomMargin = 200 })
            },
        )
    }
}
