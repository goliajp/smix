package dev.smix.fixture

import android.app.Activity
import android.hardware.display.DisplayManager
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.widget.TextView

/// A screen that follows the gravity sensor between the two landscapes
/// (`sensorLandscape` in the manifest), whatever rotation the user locked,
/// and says which one it is on: the subject for turning an emulator by its
/// sensor rather than by the user's rotation. A turn from one landscape to
/// the other does not recreate the activity, so the rotation is read again
/// whenever the display changes.
class SensorActivity : Activity() {
    private lateinit var shown: TextView
    private val listener = object : DisplayManager.DisplayListener {
        override fun onDisplayAdded(displayId: Int) {}
        override fun onDisplayRemoved(displayId: Int) {}
        override fun onDisplayChanged(displayId: Int) = show()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        shown = TextView(this).apply { id = R.id.sensor_rotation }
        setContentView(shown)
        show()
        getSystemService(DisplayManager::class.java).registerDisplayListener(listener, Handler(Looper.getMainLooper()))
    }

    override fun onDestroy() {
        getSystemService(DisplayManager::class.java).unregisterDisplayListener(listener)
        super.onDestroy()
    }

    private fun show() {
        @Suppress("DEPRECATION")
        shown.text = "rotation ${windowManager.defaultDisplay.rotation}"
    }
}
