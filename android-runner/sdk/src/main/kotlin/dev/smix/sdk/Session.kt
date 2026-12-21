// Driving seam for the Kotlin SDK: `Driver` (sense + session lifecycle)
// and `Session` (act) interfaces that `App` holds, plus their default
// UniFFI-backed implementations.
//
// App takes a Driver + Session in its constructor; the default impls
// wrap the UniFFI Kotlin bindings `uniffi.smix.SmixDriver` /
// `uniffi.smix.SmixSession`. JVM unit tests inject in-memory mocks so
// they don't trigger JNA initialization (which can't load
// `libuniffi_smix.so` on host macOS — that .so is Android-only). This
// mirrors the SelectorResolver seam.
//
// The FFI methods take a trailing `CancelToken?`; the seam hides it and
// the default impls pass `null` (mirror the Swift SDK passing
// `cancel: nil`).

package dev.smix.sdk

import kotlin.time.Duration
import uniffi.smix.DriveException
import uniffi.smix.TypedReadFfi

/**
 * Sensing + session-lifecycle surface: the accessibility tree, opening
 * a session, and listing the runner's open sessions. Default impl wraps
 * `uniffi.smix.SmixDriver`.
 */
interface Driver {
    /** The accessibility tree as JSON — the exact shape the resolver takes. */
    suspend fun tree(): String

    /** Open a session bound to [bundleId]. */
    suspend fun openSession(bundleId: String): Session

    /** The sessions the runner currently holds open, as JSON. */
    suspend fun listSessions(): String
}

/**
 * Acting surface on an open session. Default impl wraps
 * `uniffi.smix.SmixSession`.
 */
interface Session {
    /** The runner's token for this session. */
    fun id(): String

    /** Launch the session's app. */
    suspend fun launchApp()

    /**
     * Tap the element with this accessibility id. Returns whether the
     * runner found one to tap. This is how the SDK taps: it resolves a
     * selector to an id and passes it here, so no coordinate crosses the
     * boundary. The runner looks for the element for [lookFor]: its last
     * look begins at or after that and runs whole, so zero is one look. A
     * negative [lookFor] is refused before any request.
     */
    suspend fun tapById(id: String, lookFor: Duration): Boolean

    /** Tap at a normalized coordinate, both in `0.0..1.0`. */
    suspend fun tapAtNormCoord(nx: Double, ny: Double)

    /**
     * Empty the field tapped as [tappedId], type [text] into it and return
     * what the field read.
     */
    suspend fun fill(
        text: String,
        tappedId: String,
        reads: String? = null,
        secret: Boolean = false,
    ): TypedReadFfi

    /** Type into the focused element and return what the runner could verify. */
    suspend fun inputText(
        text: String,
        reads: String? = null,
        secret: Boolean = false,
        tappedId: String? = null,
    ): TypedReadFfi

    /** Press a hardware-like key. [key] is a runner name ("return", "arrowUp"). */
    suspend fun pressKey(key: String)

    /** Swipe once, the finger moving in the named direction. */
    suspend fun swipeOnce(direction: String)

    /** System alerts / permission dialogs currently on screen, as JSON. */
    suspend fun systemPopups(): String

    /** Terminate the session's app. */
    suspend fun terminateApp()

    /** Relaunch the session's app in place. */
    suspend fun relaunchApp()

    /** Renew the session's activation so the app stays foregrounded. */
    suspend fun renewActivation()

    /** Close the session, releasing the runner's cached binding (idempotent). */
    suspend fun close()
}

/**
 * Default [Driver] — UniFFI-backed, pointing at a runner on [port] of
 * this machine. Constructing this loads the UniFFI binding, so it is
 * built only by [Smix.launchApp] on-device; host unit tests inject a
 * mock instead.
 */
internal class FfiDriver(port: UShort) : Driver {
    private val inner = uniffi.smix.SmixDriver(port)

    override suspend fun tree(): String = inner.tree(null)

    override suspend fun openSession(bundleId: String): Session =
        FfiSession(inner.openSession(bundleId, null))

    override suspend fun listSessions(): String = inner.listSessions(null)
}

/** Default [Session] — UniFFI-backed, wrapping an `uniffi.smix.SmixSession`. */
internal class FfiSession(private val inner: uniffi.smix.SmixSession) : Session {
    override fun id(): String = inner.id()

    override suspend fun launchApp() = inner.launchApp(null)

    override suspend fun tapById(id: String, lookFor: Duration): Boolean =
        inner.tapById(id, lookBoundMs(lookFor), null)

    override suspend fun tapAtNormCoord(nx: Double, ny: Double) = inner.tapAtNormCoord(nx, ny, null)

    override suspend fun fill(
        text: String,
        tappedId: String,
        reads: String?,
        secret: Boolean,
    ): TypedReadFfi = inner.fill(text, tappedId, reads, secret, null)

    override suspend fun inputText(
        text: String,
        reads: String?,
        secret: Boolean,
        tappedId: String?,
    ): TypedReadFfi = inner.inputText(text, reads, secret, tappedId, null)

    override suspend fun pressKey(key: String) = inner.pressKey(key, null)

    override suspend fun swipeOnce(direction: String) = inner.swipeOnce(direction, null)

    override suspend fun systemPopups(): String = inner.systemPopups(null)

    override suspend fun terminateApp() = inner.terminateApp(null)

    override suspend fun relaunchApp() = inner.relaunchApp(null)

    override suspend fun renewActivation() = inner.renewActivation(null)

    override suspend fun close() = inner.close(null)
}

/**
 * [lookFor] in the whole milliseconds the library takes, refused as the
 * library refuses a value before any request when it is negative: as a
 * `ULong` it would wrap to the longest bound there is.
 */
internal fun lookBoundMs(lookFor: Duration): ULong {
    if (lookFor.isNegative()) {
        throw DriveException.Transport("tapById: lookFor $lookFor is negative", null, "flow", null)
    }
    return lookFor.inWholeMilliseconds.toULong()
}
