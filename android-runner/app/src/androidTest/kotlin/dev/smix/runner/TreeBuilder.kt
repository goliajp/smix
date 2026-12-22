package dev.smix.runner

import android.os.Build
import android.app.UiAutomation
import android.graphics.Rect
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import org.json.JSONArray
import org.json.JSONObject

/// Build A11yNode JSON tree from UiAutomation windows. Walks every
/// attached window's AccessibilityNodeInfo tree and merges under a
/// virtual root so the host driver sees foreground app + system windows
/// in a single dump.
object TreeBuilder {
    fun fromWindows(
        automation: UiAutomation,
        display: Pair<Int, Int>,
        hollow: String? = null,
        appWindowIds: Set<Int> = emptySet(),
    ): JSONObject {
        val rootChildren = JSONArray()
        val unreadable = mutableListOf<Int>()
        // Emptied once here, every node below is fetched fresh, its
        // subtree prefetched in the same call; refreshing each one again
        // was a call per node, and on an emulator whose guest CPUs were
        // held by busy loops a tree of the system windows took 240-490 ms
        // that way. Before API 34 there is no cache to empty.
        val fresh = Build.VERSION.SDK_INT >= 34 && automation.clearCache()
        for (window in automation.windows) {
            if (hollow != null && TreeWire.hollowById(window.type, window.id, appWindowIds)) {
                rootChildren.put(hollowWindow(window, hollow))
                continue
            }
            // A window whose root cannot be read is counted, not
            // dropped in silence: absent from the tree and "that app
            // has no accessibility nodes" look identical to the caller,
            // and one of them is smix's problem.
            val node = window.root
            if (node == null) {
                unreadable += window.type
                continue
            }
            try {
                val pkg = node.packageName?.toString()
                val obj = nodeToJson(node, walk = !TreeWire.leavesHollow(window.type, pkg, hollow), refresh = !fresh)
                if (obj == null) {
                    unreadable += window.type
                    continue
                }
                // A window's own type decides one role that no node class
                // can: the input-method window is the software keyboard.
                // Without this the tree had no keyboard in it at all,
                // while `keyboardIsUp()` two hundred lines up has been
                // reading the very same window type for releases — the
                // capability was in the driver and not in the tree, which
                // is the one place every verb can reach it from.
                TreeWire.roleForWindowType(window.type)?.let { obj.put("role", it) }
                obj.put(
                    "window",
                    TreeWire.windowJson(window.type, pkg, window.isFocused, window.layer, touchableOf(window)),
                )
                rootChildren.put(obj)
            } finally {
                node.recycle()
            }
        }
        return TreeWire.windowRootJson(display.first, display.second, rootChildren, TreeWire.unreadableKinds(unreadable))
    }

    /// The hollow app's window, from the window alone: where it is, its
    /// layer, its focus and where it takes touches — what the host places
    /// the probe's tree by. Its root is not read.
    private fun hollowWindow(
        window: android.view.accessibility.AccessibilityWindowInfo,
        pkg: String,
    ): JSONObject {
        val b = Rect()
        window.getBoundsInScreen(b)
        return TreeWire.nodeJson(
            rawType = "android.view.Window",
            identifier = null,
            label = null,
            text = null,
            placeholder = null,
            x = b.left,
            y = b.top,
            w = b.width(),
            h = b.height(),
            hasFocus = window.isFocused,
            children = JSONArray(),
        ).put("window", TreeWire.windowJson(window.type, pkg, window.isFocused, window.layer, touchableOf(window)))
    }

    /// Where `window` takes touches, each rectangle as `[left, top, width, height]`.
    private fun touchableOf(window: android.view.accessibility.AccessibilityWindowInfo): List<IntArray> =
        HitReader.touchRects(window).map { intArrayOf(it.left, it.top, it.right - it.left, it.bottom - it.top) }

    /// `null` when the node no longer exists: its subtree is left out.
    private fun nodeToJson(
        node: AccessibilityNodeInfo,
        walk: Boolean = true,
        refresh: Boolean = true,
        delegated: Map<AccessibilityNodeInfo, IntArray> = emptyMap(),
    ): JSONObject? {
        // Every node is refreshed, as /tap-by-id does: after chained NavHost transitions cached
        // descendants stay stale even when the root was refreshed. `refresh` answers false when
        // the view behind the node is gone, and reporting it would show what is no longer there.
        if (refresh && !node.refresh()) return null
        val rect = Rect()
        node.getBoundsInScreen(rect)
        val handed = TouchDelegates.handedOut(node, rect, delegated)
        val childArr = JSONArray()
        for (i in 0 until if (walk) node.childCount else 0) {
            val child = node.getChild(i) ?: continue
            try {
                nodeToJson(child, refresh = refresh, delegated = handed)?.let { childArr.put(it) }
            } finally {
                child.recycle()
            }
        }
        return TreeWire.nodeJson(
            rawType = node.className?.toString() ?: "",
            identifier = node.viewIdResourceName,
            label = node.contentDescription?.toString(),
            text = FieldText.held(node.text, node.isShowingHintText),
            placeholder = node.hintText?.toString(),
            x = rect.left,
            y = rect.top,
            w = rect.right - rect.left,
            h = rect.bottom - rect.top,
            enabled = node.isEnabled,
            selected = node.isSelected,
            hasFocus = node.isFocused,
            visible = node.isVisibleToUser || (rect.width() > 0 && rect.height() > 0),
            children = childArr,
            touch = delegated[node],
            checked = if (node.isCheckable) node.isChecked else null,
            drawingOrder = node.drawingOrder,
            takesTouches = HitReader.actsOnATouch(node),
            value = TreeWire.stateValue(node.className?.toString() ?: "", node.isEditable, node.stateDescription),
        )
    }
}
