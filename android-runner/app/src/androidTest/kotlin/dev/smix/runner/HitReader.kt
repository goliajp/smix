package dev.smix.runner

import android.app.Instrumentation
import android.graphics.Rect
import android.graphics.Region
import android.graphics.RegionIterator
import android.os.Bundle
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import org.json.JSONArray

/// What a touch is about to be delivered to — see [HitChain]. Only the
/// nodes containing the point are read: the geometry is decided there, and
/// refreshing a whole tree on every tap would cost the walk `/tree` already
/// pays for.
class HitReader(private val instrumentation: Instrumentation) {
    /// The chain under `(px, py)` from `reader`, the tree the caller aimed
    /// from, and only that one; see [HitChain.read]. `app` is the package
    /// whose probe answers for the semantics tree.
    fun read(reader: HitChain.Reader, app: String?, display: HitChain.Box, px: Int, py: Int): HitChain.Reading {
        val windows = instrumentation.automation.windows.mapNotNull { w ->
            val root = w.root ?: return@mapNotNull null
            try {
                val wb = Rect()
                w.getBoundsInScreen(wb)
                HitChain.Window(
                    w.layer,
                    HitChain.Box(wb.left, wb.top, wb.right, wb.bottom),
                    node(root, px, py),
                    pkg = root.packageName?.toString(),
                    application = w.type == AccessibilityWindowInfo.TYPE_APPLICATION,
                    touch = touchRects(w),
                )
            } finally {
                root.recycle()
            }
        }
        val answer = if (reader == HitChain.Reader.SEMANTICS && app != null) probeTree(app) else null
        if (answer is ProbeTree.Refused) return HitChain.Reading.Unreadable(reader, answer.why)
        val roots = (answer as? ProbeTree.Roots)?.let { HitChain.nodesFromProbe(JSONArray(it.json)) }
        return HitChain.read(reader, windows, px, py, app, roots, display)
    }

    /// What `app`'s probe answers, or null when asking it threw. An answer
    /// can be a refusal with its reason, which the host is told. Asked for
    /// the screen as it is now: a kept reading, which a look may be given,
    /// is no tree to judge a touch by.
    private fun probeTree(app: String): ProbeTree? = try {
        ProbeCall.tree(instrumentation.context, app, Bundle().apply { putBoolean("fresh", true) })
    } catch (_: Exception) {
        // the reading says the probe did not answer, as with no probe at
        // all, and the host is told so rather than handed the projection's
        // chain as if it were this.
        null
    }

    companion object {
        /// Whether the tree says a touch at `n` stops there.
        fun actsOnATouch(n: AccessibilityNodeInfo): Boolean =
            n.isClickable || n.isLongClickable || n.isCheckable

        /// Each rectangle where `window` takes touches.
        fun touchRects(window: AccessibilityWindowInfo): List<HitChain.Box> {
            val region = Region()
            window.getRegionInScreen(region)
            val rects = mutableListOf<HitChain.Box>()
            val it = RegionIterator(region)
            val r = Rect()
            while (it.next(r)) rects.add(HitChain.Box(r.left, r.top, r.right, r.bottom))
            return rects
        }
    }

    private fun node(n: AccessibilityNodeInfo, px: Int, py: Int): HitChain.Node {
        n.refresh()
        val r = Rect()
        n.getBoundsInScreen(r)
        val kids = mutableListOf<HitChain.Node>()
        for (i in 0 until n.childCount) {
            val c = n.getChild(i) ?: continue
            try {
                val cr = Rect()
                c.getBoundsInScreen(cr)
                if (cr.contains(px, py)) kids.add(node(c, px, py))
            } finally {
                c.recycle()
            }
        }
        return HitChain.Node(
            id = n.viewIdResourceName?.let(TreeWire::shortResourceId) ?: "",
            label = n.contentDescription?.toString() ?: "",
            bounds = HitChain.Box(r.left, r.top, r.right, r.bottom),
            children = kids,
            drawingOrder = n.drawingOrder,
            // the tree says which nodes act on a touch, not which ones a
            // View's own code keeps: one that does not say is not known to
            // take it. SystemUI's shade window holds a full-screen keyguard
            // container over a heads-up notification, and read as taking
            // every touch it made a tap that opened the app a miss
            touch = if (actsOnATouch(n)) {
                HitChain.Touch.TAKES
            } else {
                HitChain.Touch.MAYBE
            },
        )
    }
}
