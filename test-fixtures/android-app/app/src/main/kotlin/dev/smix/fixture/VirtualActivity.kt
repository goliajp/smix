package dev.smix.fixture

import android.app.Activity
import android.os.Bundle

/** A chart whose bars are only virtual accessibility nodes, on a screen of plain Views. */
class VirtualActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(virtualContent(this).apply { fitsSystemWindows = true })
    }
}
