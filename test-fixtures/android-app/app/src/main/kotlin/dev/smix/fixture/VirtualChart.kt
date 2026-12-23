package dev.smix.fixture

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.os.Bundle
import android.view.MotionEvent
import android.widget.FrameLayout
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import androidx.customview.widget.ExploreByTouchHelper

/**
 * A chart that draws its own bars, the shape of a consumer's flow plot:
 * one View that decides its touches in `onTouchEvent`, is not clickable,
 * and tells accessibility about its bars through `ExploreByTouchHelper`.
 *
 * Node 0 is the whole chart and has no id, as the consumer's has. The bars
 * are `<package>:id/<prefix>-<n>`; bar 4 also has a text of its own.
 *
 * The bar last touched is the selected one. Bar 4 can also be checked, and
 * a touch on it turns that over.
 */
class VirtualChart(
    context: Context,
    private val prefix: String,
    private val onBar: (Int) -> Unit,
) : FrameLayout(context) {
    private val paint = Paint()
    private val bars = listOf(
        Bar(1, 0, 60),
        Bar(4, 70, 130),
        Bar(2, 140, 200),
        Bar(3, 700, 760),
    )

    private var selected = 0
    private var checked = false

    private class Bar(val number: Int, val topDp: Int, val bottomDp: Int)

    private val helper = object : ExploreByTouchHelper(this) {
        override fun getVirtualViewAt(x: Float, y: Float): Int = barAt(x, y) ?: 0

        override fun getVisibleVirtualViews(ids: MutableList<Int>) {
            ids.add(0)
            bars.forEach { ids.add(it.number) }
        }

        @Suppress("DEPRECATION")
        override fun onPopulateNodeForVirtualView(id: Int, node: AccessibilityNodeInfoCompat) {
            val bar = bars.firstOrNull { it.number == id }
            if (bar == null) {
                node.contentDescription = "virtual chart"
                node.setBoundsInParent(Rect(0, 0, width, height))
                return
            }
            node.viewIdResourceName = "${context.packageName}:id/$prefix-${bar.number}"
            node.contentDescription = "Bar number ${bar.number}"
            if (bar.number == 4) node.text = "fourth bar"
            node.isSelected = bar.number == selected
            node.isCheckable = bar.number == 4
            if (bar.number == 4) node.isChecked = checked
            node.setBoundsInParent(rect(bar))
        }

        override fun onPerformActionForVirtualView(id: Int, action: Int, args: Bundle?): Boolean = false
    }

    init {
        setWillNotDraw(false)
        ViewCompat.setAccessibilityDelegate(this, helper)
    }

    private fun px(dp: Int): Int = (dp * resources.displayMetrics.density).toInt()

    private fun rect(bar: Bar) = Rect(0, px(bar.topDp), width, px(bar.bottomDp))

    private fun barAt(x: Float, y: Float): Int? =
        bars.firstOrNull { rect(it).contains(x.toInt(), y.toInt()) }?.number

    override fun onDraw(canvas: Canvas) {
        for (bar in bars) {
            paint.color = Color.HSVToColor(floatArrayOf(bar.number * 80f, 0.5f, 0.9f))
            canvas.drawRect(rect(bar), paint)
        }
    }

    @Suppress("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_UP) barAt(event.x, event.y)?.let(::touched)
        return true
    }

    private fun touched(bar: Int) {
        val before = selected
        selected = bar
        if (bar == 4) checked = !checked
        helper.invalidateVirtualView(before)
        helper.invalidateVirtualView(bar)
        onBar(bar)
    }

    companion object {
        /** Tall enough that bar 3 is below the part of it the screens show. */
        const val HEIGHT_DP = 760
    }
}
