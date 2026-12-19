package dev.smix.runner

import org.json.JSONObject

/// What the host is told of the app's probe.
object ProbeWire {
    /// `library` is the smix release the probe was built from. `unread` is
    /// the probe's own words for what is on this device's screen and not in
    /// its tree, null when nothing is or the probe is too old to say.
    data class Hello(val app: String, val library: String, val unread: String?)

    /// The answer to `hollow=@probe`. `unread` is the rest of the line: a
    /// host too old for it reads the app and the library and stops there.
    fun header(hello: Hello?): String = when {
        hello == null -> "absent"
        else -> listOfNotNull("present", hello.app, hello.library, hello.unread).joinToString(" ")
    }

    /// `app` is the package the probe answered for — the one the caller
    /// named, or the one holding the focus when it named none. The host
    /// needs it to tell the app's windows from everyone else's.
    /// `library` is the smix release the app's probe was built from; null
    /// for a probe too old to say.
    /// `sampleLateMs` is how long ago the probe's sampler last looked, and
    /// `framesPending` whether a Compose root has work waiting for a frame;
    /// each null for a probe too old to say.
    /// `unread` is [Hello.unread].
    fun presentBody(
        app: String,
        version: String,
        roots: Int,
        quietMs: Long,
        library: String? = null,
        sampleLateMs: Long? = null,
        framesPending: Boolean? = null,
        unread: String? = null,
    ): String =
        JSONObject()
            .put("present", true)
            .put("app", app)
            .put("version", version)
            .put("roots", roots)
            .put("quietMs", quietMs)
            .apply { if (library != null) put("library", library) }
            .apply { if (sampleLateMs != null) put("sampleLateMs", sampleLateMs) }
            .apply { if (framesPending != null) put("framesPending", framesPending) }
            .apply { if (unread != null) put("unread", unread) }
            .toString()
}
