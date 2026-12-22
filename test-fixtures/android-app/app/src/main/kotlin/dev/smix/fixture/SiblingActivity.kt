package dev.smix.fixture

import android.app.Activity
import android.graphics.Color
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.widget.Button
import android.widget.FrameLayout
import android.widget.TextView

/**
 * Two buttons of one window, each wholly under a view added after it.
 *
 * What lies over `sibling_covered` takes every touch on it: no touch
 * reaches the button until `sibling_uncover` takes that view away, and
 * `sibling_cover_count` counts the touches it took. What lies over
 * `sibling_shaded` takes none, so the button under it is pressed through
 * it. `sibling_covered_count` and `sibling_shaded_count` count the
 * presses.
 */
class SiblingActivity : Activity() {
    private val root by lazy { FrameLayout(this) }

    private fun px(dp: Int): Int = (dp * resources.displayMetrics.density).toInt()

    private fun place(v: View, top: Int, width: Int, height: Int) {
        root.addView(
            v,
            FrameLayout.LayoutParams(width, px(height), Gravity.TOP or Gravity.CENTER_HORIZONTAL)
                .apply { topMargin = px(top) },
        )
    }

    /** A line at [top] that says how often it was told of a touch. */
    private fun counter(id: Int, what: String, top: Int): () -> Unit {
        var told = 0
        val line = TextView(this).apply { this.id = id; text = "$what 0" }
        place(line, top, MATCH_PARENT, 32)
        return { told += 1; line.text = "$what $told" }
    }

    private fun button(id: Int, says: String, top: Int, press: () -> Unit) {
        val button = Button(this).apply {
            this.id = id
            text = says
            // a raised button is drawn, and touched, above a later sibling at rest
            stateListAnimator = null
            elevation = 0f
            setOnClickListener { press() }
        }
        place(button, top, px(160), 48)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val covered = counter(R.id.sibling_covered_count, "covered", 80)
        val shaded = counter(R.id.sibling_shaded_count, "shaded", 120)
        val taken = counter(R.id.sibling_cover_count, "cover", 160)

        button(R.id.sibling_covered, "Covered", 240, covered)
        val cover = FrameLayout(this).apply {
            id = R.id.sibling_cover
            contentDescription = "the cover"
            setBackgroundColor(Color.argb(160, 90, 90, 90))
            setOnClickListener { taken() }
        }
        place(cover, 220, MATCH_PARENT, 90)

        button(R.id.sibling_shaded, "Shaded", 360, shaded)
        val shade = View(this).apply {
            id = R.id.sibling_shade
            contentDescription = "the shade"
            setBackgroundColor(Color.argb(80, 90, 90, 90))
        }
        place(shade, 340, MATCH_PARENT, 90)

        button(R.id.sibling_uncover, "Take it away", 460) { root.removeView(cover) }
        setContentView(root)
    }
}
