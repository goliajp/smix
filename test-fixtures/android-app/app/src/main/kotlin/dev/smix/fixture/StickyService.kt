package dev.smix.fixture

import android.app.Service
import android.content.Intent
import android.os.IBinder

/// A background service the system starts again after its process is
/// ended. Not a foreground one: a foreground service makes
/// `sim terminate --reclaim` refuse rather than end the process, and what
/// is read is whether the process comes back by itself.
class StickyService : Service() {
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int = START_STICKY

    override fun onBind(intent: Intent?): IBinder? = null
}
