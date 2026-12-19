package dev.smix.fixture

import android.app.Dialog
import android.content.Context
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.NumberPicker
import android.widget.ScrollView
import android.widget.TextView

/**
 * What the two virtual-node screens show: a [VirtualChart] in a scrolling
 * frame that cuts off its bar 3, a clickable panel over its bar 2, and a
 * button that opens the same chart in a dialog. Above it a `NumberPicker`,
 * whose provider answers for the field inside it with a node of its own.
 *
 * `virtual_result` says which bar the chart took a touch on, and
 * `virtual_cover_taps` how many the panel took.
 */
internal fun virtualContent(context: Context): View {
    val px = { dp: Int -> (dp * context.resources.displayMetrics.density).toInt() }
    val result = TextView(context).apply { id = R.id.virtual_result; text = "bar none" }
    val coverTaps = TextView(context).apply { id = R.id.virtual_cover_taps; text = "cover 0" }
    var covered = 0
    val cover = View(context).apply {
        id = R.id.virtual_cover
        setBackgroundColor(0x66000000)
        setOnClickListener { covered += 1; coverTaps.text = "cover $covered" }
    }
    val chart = VirtualChart(context, "virtual-bar") { result.text = "bar $it" }
    val page = FrameLayout(context).apply {
        addView(chart, FrameLayout.LayoutParams(MATCH_PARENT, px(VirtualChart.HEIGHT_DP)))
        // over bar 2 and no other
        addView(cover, FrameLayout.LayoutParams(MATCH_PARENT, px(60)).apply { topMargin = px(140) })
    }
    return LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        addView(result, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        addView(coverTaps, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        addView(Button(context).apply {
            id = R.id.virtual_open_dialog
            text = "open chart"
            setOnClickListener { virtualDialog(context).show() }
        })
        addView(NumberPicker(context).apply { minValue = 0; maxValue = 9; value = 5 })
        addView(ScrollView(context).apply {
            id = R.id.virtual_scroll
            addView(page, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }, LinearLayout.LayoutParams(MATCH_PARENT, px(400)))
    }
}

private fun virtualDialog(context: Context): Dialog = Dialog(context).apply {
    val px = { dp: Int -> (dp * context.resources.displayMetrics.density).toInt() }
    val result = TextView(context).apply { id = R.id.virtual_dialog_result; text = "dialog bar none" }
    val chart = VirtualChart(context, "virtual-dialog-bar") { result.text = "dialog bar $it" }
    setContentView(
        LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            addView(result, LinearLayout.LayoutParams(px(260), WRAP_CONTENT))
            addView(chart, LinearLayout.LayoutParams(px(260), px(210)))
        },
    )
}
