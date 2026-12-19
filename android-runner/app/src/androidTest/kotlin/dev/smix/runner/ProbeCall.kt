package dev.smix.runner

import android.content.Context
import android.net.Uri
import android.os.Bundle

/// One call into the app's probe, over an unstable provider connection that
/// is released before returning.
///
/// `ContentResolver.call` holds a stable reference while the call runs, and
/// the system kills every holder of a stable reference when the provider's
/// process dies. A flow that stops the app while the runner reads its tree
/// took the runner down with it ("depends on provider … in dying proc").
/// An unstable client sees the death as a DeadObjectException instead.
///
/// Throws IllegalArgumentException when nothing declares the authority,
/// the same as `ContentResolver.call`: callers read that as "no probe in
/// this build", which is the ordinary case.
object ProbeCall {
    fun call(ctx: Context, app: String, method: String, extras: Bundle? = null): Bundle? {
        val client = client(ctx, app) ?: throw IllegalArgumentException("Unknown authority $app.smixprobe")
        return client.use { it.call(method, null, extras) }
    }

    private fun client(ctx: Context, app: String) =
        ctx.contentResolver.acquireUnstableContentProviderClient(Uri.parse("content://$app.smixprobe"))

    /// The tree `app`'s probe gives, or why it gives none. Throws what the
    /// system or an older probe throws when it is asked.
    fun tree(ctx: Context, app: String, extras: Bundle? = null): ProbeTree {
        val client = client(ctx, app) ?: return ProbeTree.NoProbe
        val said = client.use { it.call("tree", null, extras) }
        return ProbeTree.of(app, said?.getString("tree"), said?.getString("reason"), said?.getString("error"))
    }

    /// What `app`'s probe says of itself, when `app` carries a probe
    /// that answers; null for no app, no probe, or one that refuses — what
    /// `/probe` answers `present:false` to.
    fun hello(ctx: Context, app: String?): ProbeWire.Hello? {
        if (app.isNullOrEmpty()) return null
        val hello = try {
            call(ctx, app, "hello")
        } catch (e: Exception) {
            null
        } ?: return null
        return ProbeWire.Hello(app, hello.getString("library") ?: "?", hello.getString("unread"))
    }

    /// `/probe`'s answer about `app`: whether its probe is there and, when
    /// it is, what it says of itself and of how still its tree has been.
    fun presence(ctx: Context, app: String): String {
        return try {
            val hello = call(ctx, app, "hello")
            if (hello == null) {
                """{"present":false,"why":"$app has no smix probe in this build"}"""
            } else {
                // Milliseconds the semantics tree has looked unchanged, or
                // -1 for "never looked". Not a boolean: the caller decides
                // how still is still enough, and a boolean would bake that
                // threshold in here where nobody can see it.
                val idle = call(ctx, app, "idle")
                val quiet = idle?.getLong("quietMs") ?: -1L
                // absent from a probe older than the field: null, not -1
                val late = idle?.takeIf { it.containsKey("sampleLateMs") }?.getLong("sampleLateMs")
                val pending = idle?.takeIf { it.containsKey("framesPending") }?.getBoolean("framesPending")
                val roots = hello.getInt("roots", 0)
                val version = hello.getString("version") ?: "?"
                val unread = hello.getString("unread")
                ProbeWire.presentBody(app, version, roots, quiet, hello.getString("library"), late, pending, unread)
            }
        } catch (e: IllegalArgumentException) {
            // Resolving an authority nothing declares throws rather than
            // returning null, and this is the ORDINARY case: almost no app
            // carries the probe. Reading it back as an exception would make
            // the normal state look like a fault, which is how a caller
            // learns to ignore the field.
            """{"present":false,"why":"$app declares no smix probe — it is not in this build"}"""
        } catch (e: SecurityException) {
            // There and refusing. A different problem from not being there,
            // and the caller can act on the difference: the probe answers
            // adb, the host app, and smix's own instrumentation.
            """{"present":false,"why":"$app has a smix probe and it refused this caller"}"""
        } catch (e: Exception) {
            """{"present":false,"why":"asking $app.smixprobe raised ${e.javaClass.simpleName}"}"""
        }
    }
}
