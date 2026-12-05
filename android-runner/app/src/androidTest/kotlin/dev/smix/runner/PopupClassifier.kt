package dev.smix.runner

import android.view.accessibility.AccessibilityNodeInfo
import org.json.JSONArray

/// Classify a window as dialog-like + walk title/body/buttons. Compose
/// AlertDialog hosts in a separate window with `isDialog=true` OR
/// `type=APPLICATION_PANEL` on API 24+. Fallback heuristic: small window
/// bounds (not full-screen) + has button-like children.
object PopupClassifier {
    /// The name of a thing a caller could press, or null.
    ///
    /// One rule, used by all three things that ask about buttons: is
    /// this window a popup, what is on it, and which node does an id
    /// refer to. They used to ask differently — the listing matched any
    /// class or resource id containing the word "button", the action
    /// route matched class names only — and the navigation bar has a
    /// container called `nav_buttons`. Measured on emulator-5554
    /// 2026-09-23: with the keyboard up, the listing offered the
    /// navigation bar as a popup carrying one nameless button.
    ///
    /// So the question is asked of the node rather than of its
    /// spelling: does it take a click, and can it be named. A button
    /// nobody can name cannot be asked for by a caller either.
    fun pressLabel(node: AccessibilityNodeInfo): String? {
        if (!node.isClickable) return null
        val own = node.text?.toString().orEmpty()
        if (own.isNotEmpty()) return own
        val described = node.contentDescription?.toString().orEmpty()
        if (described.isNotEmpty()) return described
        // Compose wraps the clickable in a parent whose sibling holds
        // the visible label.
        return findSiblingText(node)?.takeIf { it.isNotEmpty() }
    }

    /// Is there anything in this window a caller could press?
    ///
    /// The other half of the popup decision, which lives in
    /// `WindowRules` on the unit-testable side. This half has to walk
    /// `AccessibilityNodeInfo`, so it stays here.
    fun hasPressable(node: AccessibilityNodeInfo): Boolean {
        if (pressLabel(node) != null) return true
        for (i in 0 until node.childCount) {
            val child = node.getChild(i) ?: continue
            try {
                if (hasPressable(child)) return true
            } finally {
                child.recycle()
            }
        }
        return false
    }

    /// Find title — first TextView/Text child within dialog that's NOT a
    /// button label.
    fun findTitle(root: AccessibilityNodeInfo): String? {
        return findFirstNonButtonText(root)
    }

    /// Find body — second TextView (after title), skipping button labels.
    fun findBody(root: AccessibilityNodeInfo, title: String?): String? {
        return findFirstNonButtonText(root, skipText = title)
    }

    private fun findFirstNonButtonText(
        node: AccessibilityNodeInfo,
        skipText: String? = null,
        seen: MutableSet<String> = mutableSetOf(),
    ): String? {
        val cls = node.className?.toString() ?: ""
        val text = node.text?.toString()
        if (text != null && text.isNotEmpty() && !cls.endsWith("Button")) {
            if (text != skipText && !seen.contains(text)) {
                seen.add(text)
                return text
            }
        }
        for (i in 0 until node.childCount) {
            val child = node.getChild(i) ?: continue
            try {
                val found = findFirstNonButtonText(child, skipText, seen)
                if (found != null) return found
            } finally {
                child.recycle()
            }
        }
        return null
    }

    /// Walk all button-class descendants + return JSONArray of {id, label,
    /// role, destructive}.
    fun collectButtons(root: AccessibilityNodeInfo): JSONArray {
        val arr = JSONArray()
        collectButtonsRecursive(root, arr)
        return arr
    }

    private fun collectButtonsRecursive(node: AccessibilityNodeInfo, arr: JSONArray) {
        val label = pressLabel(node)
        if (label != null) {
            val viewId = node.viewIdResourceName ?: ""
            val short = viewId.substringAfter(":id/", viewId)
            val id = PopupWire.buttonId(short, label)
            val role = PopupWire.buttonRole(id, label)
            arr.put(PopupWire.buttonEntry(id, label, role))
        }
        for (i in 0 until node.childCount) {
            val child = node.getChild(i) ?: continue
            try {
                collectButtonsRecursive(child, arr)
            } finally {
                child.recycle()
            }
        }
    }

    /// Compose pattern: TextButton renders as a ViewGroup containing a
    /// TextView (label) + a Button-class node (interactable). Get parent
    /// + look at siblings for a TextView with text.
    private fun findSiblingText(buttonNode: AccessibilityNodeInfo): String? {
        val parent = buttonNode.parent ?: return null
        try {
            for (i in 0 until parent.childCount) {
                val sibling = parent.getChild(i) ?: continue
                try {
                    val sCls = sibling.className?.toString() ?: ""
                    val sText = sibling.text?.toString()
                    if (sText != null && sText.isNotEmpty() && !sCls.endsWith("Button")) {
                        return sText
                    }
                } finally {
                    sibling.recycle()
                }
            }
        } finally {
            parent.recycle()
        }
        return null
    }

    /// Find button by id (testTag-derived OR label-lowercase fallback).
    /// Caller must recycle().
    fun findButton(root: AccessibilityNodeInfo, buttonId: String): AccessibilityNodeInfo? {
        // The id the listing would have given this node, computed the
        // same way. When these two disagreed, a caller could read an id
        // out of `/system-popups` and get `ok:false` pressing it.
        val label = pressLabel(root)
        if (label != null) {
            val viewId = root.viewIdResourceName ?: ""
            val short = viewId.substringAfter(":id/", viewId)
            if (PopupWire.buttonId(short, label).equals(buttonId, ignoreCase = true)) {
                return AccessibilityNodeInfo.obtain(root)
            }
        }
        for (i in 0 until root.childCount) {
            val child = root.getChild(i) ?: continue
            val found: AccessibilityNodeInfo? = try {
                findButton(child, buttonId)
            } finally {
                child.recycle()
            }
            if (found != null) return found
        }
        return null
    }
}
