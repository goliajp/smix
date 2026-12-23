package dev.smix.runner

import android.app.UiAutomation
import android.os.Build

/// Empty the accessibility cache once before a walk, so every node below is
/// fetched fresh with its subtree prefetched in the same call; refreshing
/// each one again is a call per node. Before API 34 there is no cache to
/// empty, and the caller refreshes each node.
internal fun clearedForWalk(automation: UiAutomation): Boolean =
    Build.VERSION.SDK_INT >= 34 && automation.clearCache()
