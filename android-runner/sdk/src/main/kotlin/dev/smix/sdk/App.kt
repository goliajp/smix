// App class — drives the act/sense pipeline over the FFI driving
// surface. A tap is: driver.tree() → resolveSelector → session.tapById.
//
// App holds both a `Driver` (tree / session list) and a `Session`
// (act), injected through the driving seam (see Session.kt) so host
// unit tests can supply in-memory mocks without loading the
// Android-only `libuniffi_smix.so`.

package dev.smix.sdk

import kotlinx.coroutines.delay
import kotlinx.serialization.json.Json
import kotlinx.serialization.builtins.ListSerializer
import kotlin.time.Duration
import kotlin.time.TimeSource
import uniffi.smix.TypedReadFfi

private const val NOT_TAPPED = "was found in the tree and the runner did not find it in its last look, also when its time past the timeout ran out after that look"

private const val NO_FILL_RESOLVER =
    "fill: this App was given a resolver and no fillResolver. Pass fillResolver to Smix.launchApp: " +
        "a FillResolver of your own beside your resolver, or neither to use the library's"

/** What a field read after typing into it. */
typealias TypedRead = TypedReadFfi

/**
 * The identifier to act by on a tree for a selector, both as JSON; null when
 * nothing matches.
 */
private typealias Pick = (treeJson: String, selectorJson: String) -> String?

/**
 * A handle to a running app on the emulator. All methods are suspend
 * to interop with Kotlin coroutines.
 *
 * Constructed via [Smix.launchApp]. Holds a [Driver] (accessibility
 * tree, session listing) and a [Session] (acting on the target app),
 * both speaking to the smix runner over the FFI boundary.
 */
class App internal constructor(
    val bundleId: String,
    internal val driver: Driver,
    internal val session: Session,
    internal val resolver: SelectorResolver = DefaultFfiResolver,
    internal val labelsResolver: LabelResolver = DefaultFfiLabelsResolver,
    fillResolver: FillResolver? = null,
    internal val screenReading: ScreenReading = DefaultFfiScreenReading,
) {
    private val fillResolver: FillResolver? = fillResolver ?: fillResolverBeside(resolver)

    // ---- act methods --------------------------------------------------

    /**
     * Tap on the first element matching [selector]. Captures an a11y
     * snapshot via the driver, resolves the selector via the Rust FFI
     * core, picks the first match, and taps it by accessibility id.
     *
     * The target is looked for until [timeout] is over; `Duration.ZERO`
     * looks once. The runner looks for the element it names for what is
     * left of [timeout] after the tree look.
     *
     * Throws when the element has no identifier or the runner did not tap it.
     * Throws [ExpectationFailure] with `code = ELEMENT_NOT_FOUND` when the
     * last look still has zero matches — populates `visibleElements` with
     * the first 20 nodes from the current tree for AI agent diagnosis.
     */
    suspend fun tap(selector: Selector, timeout: Duration = TargetLook.usual) {
        val (id, left) = lookForFirst(selector, timeout) { tree, wanted -> identifiers(tree, wanted).firstOrNull() }
        if (id.isEmpty()) {
            throw notActedOn(
                selector,
                "tap: the element that matched has no identifier, and this binding taps by identifier",
            )
        }
        if (!session.tapById(id, left)) throw notActedOn(selector, "tap: ${encodeSelectorJson(selector)} $NOT_TAPPED")
    }

    /**
     * Find the field, tap it, empty it, then type. Returns what the field
     * read. Throws when the element has no identifier, when the tap did not
     * reach it, when text was still seen in the field after clearing it, when
     * the keyboard focus was not seen in it, or when it reads other text
     * with the focus judged in it. A runner older than this SDK can type
     * without seeing the focus there: unless `focusJudged` is `in` or
     * `inBox`, the text may then have gone to another field, and the reading
     * is not `matched`.
     *
     * The field is looked for until [timeout] is over; `Duration.ZERO` looks
     * once. The runner looks for the element it taps for what is left of
     * [timeout] after the tree look. Emptying the field, typing and reading it
     * back are not under [timeout]; the runner has its own limits for them.
     *
     * Pass [reads] when the field rewrites the typed text and set
     * [secret] to keep its contents out of failures.
     *
     * Throws `DriveException`, with nothing typed, when what it matched
     * neither is nor holds what smix reads as a text field and another
     * element carries the same identifier, unless the selector matched a
     * field with that identifier too.
     */
    suspend fun fill(
        selector: Selector,
        text: String,
        timeout: Duration = TargetLook.usual,
        reads: String? = null,
        secret: Boolean = false,
    ): TypedRead {
        if (selector is Selector.Focused) {
            throw notActedOn(selector, "fill names a field. To type where the keyboard focus is, use inputText")
        }
        val named = checkNotNull(fillResolver) { NO_FILL_RESOLVER }
        val (id, left) = lookForFirst(selector, timeout) { tree, wanted ->
            try {
                named.resolve(tree, wanted, secret)
            } catch (e: Exception) {
                // JSON it cannot read is told in the words a tap has for it
                identifiers(tree, wanted)
                throw e
            }
        }
        if (id.isEmpty()) {
            throw notActedOn(
                selector,
                "fill: the element that matched has no identifier, and this binding names a field " +
                    "by its identifier. To type where the keyboard focus is, use inputText",
            )
        }
        if (!session.tapById(id, left)) {
            val said = if (secret) "the element" else encodeSelectorJson(selector)
            throw notActedOn(selector, "fill: $said $NOT_TAPPED; nothing was typed")
        }
        return session.fill(text, tappedId = id, reads = reads, secret = secret)
    }

    /**
     * Type where the keyboard focus is, after what is there. Clears nothing
     * and moves no cursor. Returns what the field read.
     */
    suspend fun inputText(text: String, reads: String? = null, secret: Boolean = false): TypedRead =
        session.inputText(text, reads = reads, secret = secret)

    suspend fun pressKey(key: KeyName) {
        session.pressKey(key.wireName)
    }

    /**
     * Swipe once across the middle of the screen. The direction is the way
     * the finger moves: `UP` brings what is below into view.
     */
    suspend fun swipe(direction: SwipeDirection) {
        session.swipeOnce(direction.wireName)
    }

    /**
     * Tap at a normalized coordinate (0..1) — the one coordinate
     * escape hatch on the API surface.
     *
     * Both [nx] and [ny] must be in `[0.0, 1.0]`. Out-of-range values
     * throw [ExpectationFailure] with code `ASSERTION_FAILED`.
     */
    suspend fun tapAtCoord(nx: Double, ny: Double) {
        if (nx !in 0.0..1.0 || ny !in 0.0..1.0) {
            throw ExpectationFailure(
                code = FailureCode.ASSERTION_FAILED,
                message = "tapAtCoord arguments out of [0,1] range: nx=$nx, ny=$ny",
                suggestions = listOf(
                    "use normalized 0..1 — for raw points, divide by viewport size",
                ),
            )
        }
        session.tapAtNormCoord(nx, ny)
    }

    suspend fun terminate() {
        session.terminateApp()
    }

    suspend fun relaunch() {
        session.relaunchApp()
    }

    private fun notActedOn(selector: Selector, message: String) = ExpectationFailure(
        code = FailureCode.ELEMENT_NOT_FOUND,
        message = message,
        selectorJson = encodeSelectorJson(selector),
    )

    /**
     * Looks for [selector] again while it is not there, until a look that
     * began after [timeout] still misses. Any other failure ends the look.
     * Returns the identifier found and what is left of [timeout], at most the
     * longest look a tap by id is sent with.
     */
    private suspend fun lookForFirst(selector: Selector, timeout: Duration, pick: Pick): Pair<String, Duration> {
        val began = TimeSource.Monotonic.markNow()
        val deadline = began + timeout
        while (true) {
            val last = deadline.hasPassedNow()
            try {
                val id = resolveFirstOrThrow(selector, pick)
                return id to (timeout - began.elapsedNow()).coerceIn(Duration.ZERO, TargetLook.tapByIdBoundMax)
            } catch (e: ExpectationFailure) {
                if (e.code != FailureCode.ELEMENT_NOT_FOUND || last) throw e
            }
            delay(POLL_TICK)
        }
    }

    private fun identifiers(treeJson: String, selectorJson: String): List<String> = try {
        resolver.resolve(treeJson, selectorJson)
    } catch (e: Exception) {
        throw ExpectationFailure(
            code = FailureCode.DRIVER_ERROR,
            message = "FFI resolveSelector raised: ${e.message}",
            selectorJson = selectorJson,
        )
    }

    /**
     * Shared snapshot + resolve + first-match-or-throw helper used by
     * [tap] / [fill]. Returns the accessibility id [pick] gives.
     *
     * `driver.tree()` returns the tree already as a JSON string in the
     * exact shape the resolver takes, so it is fed straight to the
     * resolver with no re-encode; the tree is only decoded on the miss
     * path, to populate `visibleElements`.
     */
    private suspend fun resolveFirstOrThrow(selector: Selector, pick: Pick): String {
        val treeJson = driver.tree()
        val selectorJson = encodeSelectorJson(selector)
        val firstId = pick(treeJson, selectorJson)
        if (firstId == null) {
            val tree = decodeTree(treeJson)
            throw ExpectationFailure(
                code = FailureCode.ELEMENT_NOT_FOUND,
                message = "no candidates after spatial + index filters",
                selectorJson = selectorJson,
                visibleElements = tree.flatten().take(20),
                suggestions = listOf(
                    "check `accessibilityIdentifier` is set on the target view",
                    "consider relaxing to text(...) if the label is more stable than the id",
                ),
            )
        }
        return firstId
    }

    /**
     * Decode the driver's tree JSON string into an [A11yNode]. Throws
     * [ExpectationFailure] with `code = DRIVER_ERROR` on decode failure (a
     * wire / SDK bug at the FFI boundary).
     */
    internal fun decodeTree(json: String): A11yNode = try {
        treeJson.decodeFromString(A11yNode.serializer(), json)
    } catch (e: Exception) {
        throw ExpectationFailure(
            code = FailureCode.DRIVER_ERROR,
            message = "tree JSON decode failed: ${e.message}",
        )
    }

    // ---- sense methods ------------------------------------------------

    fun find(selector: Selector): Locator = Locator(this, selector)

    suspend fun tree(): A11yNode = decodeTree(driver.tree())

    /** Collect system popup windows (permission prompts / system alerts). */
    suspend fun systemPopups(): List<SystemPopup> {
        val json = session.systemPopups()
        return try {
            popupJson.decodeFromString(ListSerializer(SystemPopup.serializer()), json)
        } catch (e: Exception) {
            throw ExpectationFailure(
                code = FailureCode.DRIVER_ERROR,
                message = "system-popups JSON decode failed: ${e.message}",
            )
        }
    }

    private companion object {
        val treeJson = Json { ignoreUnknownKeys = true }
        val popupJson = Json { ignoreUnknownKeys = true }
    }
}

/**
 * Hardware-like keys the runner can synthesize.
 */
enum class KeyName {
    RETURN, DELETE, SPACE, TAB, ESCAPE,
    ARROW_UP, ARROW_DOWN, ARROW_LEFT, ARROW_RIGHT,
    HOME, LOCK, VOLUME_UP, VOLUME_DOWN, BACK,
    ENTER,
}

/**
 * The way the finger moves in a swipe.
 */
enum class SwipeDirection {
    UP, DOWN, LEFT, RIGHT,
}

// ---- wire name mappings ---------------------------------------------

/**
 * The name the runner knows this key by. The FFI `parse_wire_enum`
 * takes camelCase names ("return", "delete", …) and there is no "enter"
 * — `ENTER` maps to "return", the same keystroke.
 */
val KeyName.wireName: String
    get() = when (this) {
        KeyName.RETURN -> "return"
        KeyName.DELETE -> "delete"
        KeyName.SPACE -> "space"
        KeyName.TAB -> "tab"
        KeyName.ESCAPE -> "escape"
        KeyName.ARROW_UP -> "arrowUp"
        KeyName.ARROW_DOWN -> "arrowDown"
        KeyName.ARROW_LEFT -> "arrowLeft"
        KeyName.ARROW_RIGHT -> "arrowRight"
        KeyName.HOME -> "home"
        KeyName.LOCK -> "lock"
        KeyName.VOLUME_UP -> "volumeUp"
        KeyName.VOLUME_DOWN -> "volumeDown"
        KeyName.BACK -> "back"
        KeyName.ENTER -> "return"
    }

val SwipeDirection.wireName: String
    get() = when (this) {
        SwipeDirection.UP -> "up"
        SwipeDirection.DOWN -> "down"
        SwipeDirection.LEFT -> "left"
        SwipeDirection.RIGHT -> "right"
    }
