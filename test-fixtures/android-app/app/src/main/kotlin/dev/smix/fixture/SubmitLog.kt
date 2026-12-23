package dev.smix.fixture

import android.util.Log

/// The tag every count of Submit presses is logged under, one line per
/// count: `submits <n>`.
const val SUBMITS_TAG = "smix-fixture-submits"

/// Writes the main screen's Submit count to the log as well as to its
/// label. The label can only be read through UiAutomation, which a
/// runner that was just stopped may still hold; a log line can be read
/// at any moment, and carries the id of the process that wrote it, so a
/// count from a process that has since ended is not taken for the count
/// of the one alive now.
fun logSubmits(count: Int) {
    Log.i(SUBMITS_TAG, "submits $count")
}
