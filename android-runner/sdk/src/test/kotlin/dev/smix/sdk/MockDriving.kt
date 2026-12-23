// JVM test seams: in-memory Driver + Session mocks and a mockApp()
// builder. App-orchestration tests inject these through the driving
// seam (Session.kt) so they exercise App logic (resolve → tapById,
// failure shapes) without loading the Android-only libuniffi_smix.so.
// Driving-wire correctness is the C8 Rust wiremock's job, not these.

package dev.smix.sdk

import kotlinx.coroutines.delay
import kotlinx.serialization.json.Json
import kotlin.time.Duration

/**
 * The JSON the Rust library answers, as its own tests record it: `tree`,
 * `sessions` or `popups`.
 */
fun libraryAnswer(name: String): String =
    checkNotNull(MockDriver::class.java.getResource("/ffi/$name.json")) {
        "the recorded $name answer is missing from the test resources"
    }.readText()

/**
 * In-memory [Driver]: answers [treeResult], or the screen the library
 * recorded when a test names none, each read taking [treeTakes].
 */
class MockDriver(
    var treeResult: A11yNode? = null,
    private val treeTakes: Duration = Duration.ZERO,
) : Driver {
    var listSessionsJson: String = libraryAnswer("sessions")
    var treeCallCount: Int = 0
        private set

    override suspend fun tree(): String {
        treeCallCount++
        delay(treeTakes)
        return treeResult?.let { Json.encodeToString(A11yNode.serializer(), it) } ?: libraryAnswer("tree")
    }

    override suspend fun openSession(bundleId: String): Session =
        throw UnsupportedOperationException("MockDriver.openSession is not used in host tests")

    override suspend fun listSessions(): String = listSessionsJson

    companion object {
        fun emptyTree(): A11yNode = A11yNode(
            rawType = "other",
            bounds = Rect(0.0, 0.0, 393.0, 852.0),
            enabled = true,
            visible = true,
            children = emptyList(),
        )
    }
}

fun matchedRead(beforeChars: UInt? = null, afterChars: UInt? = null): TypedRead = TypedRead(
    readOutcome = "matched",
    why = null,
    beforeChars = beforeChars,
    afterChars = afterChars,
    masked = null,
    warning = null,
    focusJudged = "in",
    clearedBy = null,
)

/** In-memory [Session]: records every act call for assertions. */
class MockSession(
    var idResult: String = "mock-session",
    var tapByIdResult: Boolean = true,
    var systemPopupsJson: String = "[]",
    private val fillResult: Result<TypedRead> = Result.success(matchedRead()),
    private val inputTextResult: Result<TypedRead> = Result.success(matchedRead()),
) : Session {
    data class FillCall(
        val text: String,
        val tappedId: String,
        val reads: String?,
        val secret: Boolean,
    )

    data class InputTextCall(
        val text: String,
        val reads: String?,
        val secret: Boolean,
        val tappedId: String?,
    )

    val tapByIdCalls = mutableListOf<String>()
    /** What each tap by id was told to look for, in order. */
    val tapByIdBounds = mutableListOf<Duration>()
    val tapAtNormCoordCalls = mutableListOf<Pair<Double, Double>>()
    val fillCalls = mutableListOf<FillCall>()
    val inputTextCalls = mutableListOf<InputTextCall>()
    val pressKeyCalls = mutableListOf<String>()
    val swipeOnceCalls = mutableListOf<String>()
    var launchAppCalls = 0
        private set
    var terminateAppCalls = 0
        private set
    var relaunchAppCalls = 0
        private set
    var renewActivationCalls = 0
        private set
    var closeCalls = 0
        private set

    override fun id(): String = idResult
    override suspend fun launchApp() { launchAppCalls++ }
    override suspend fun tapById(id: String, lookFor: Duration): Boolean {
        tapByIdCalls.add(id)
        tapByIdBounds.add(lookFor)
        return tapByIdResult
    }
    override suspend fun tapAtNormCoord(nx: Double, ny: Double) { tapAtNormCoordCalls.add(nx to ny) }
    override suspend fun fill(
        text: String,
        tappedId: String,
        reads: String?,
        secret: Boolean,
    ): TypedRead {
        fillCalls.add(FillCall(text, tappedId, reads, secret))
        return fillResult.getOrThrow()
    }
    override suspend fun inputText(
        text: String,
        reads: String?,
        secret: Boolean,
        tappedId: String?,
    ): TypedRead {
        inputTextCalls.add(InputTextCall(text, reads, secret, tappedId))
        return inputTextResult.getOrThrow()
    }
    override suspend fun pressKey(key: String) { pressKeyCalls.add(key) }
    override suspend fun swipeOnce(direction: String) { swipeOnceCalls.add(direction) }
    override suspend fun systemPopups(): String = systemPopupsJson
    override suspend fun terminateApp() { terminateAppCalls++ }
    override suspend fun relaunchApp() { relaunchAppCalls++ }
    override suspend fun renewActivation() { renewActivationCalls++ }
    override suspend fun close() { closeCalls++ }
}

/**
 * Build an [App] directly on the mock seams. Bypasses [Smix.launchApp],
 * which constructs the UniFFI-backed FfiDriver and would crash on host. A
 * fill goes by the first id [resolver] gives unless a test says otherwise.
 */
fun mockApp(
    tree: A11yNode? = null,
    driver: MockDriver = MockDriver(treeResult = tree),
    session: MockSession = MockSession(),
    resolver: SelectorResolver = MockSelectorResolver(),
    labelsResolver: LabelResolver = MockLabelsResolver(),
    fillResolver: FillResolver? = FillResolver { tree, selector, _ ->
        resolver.resolve(tree, selector).firstOrNull()
    },
    screenReading: ScreenReading = ScreenReading { null },
): App = App(
    bundleId = "dev.smix.fixture",
    driver = driver,
    session = session,
    resolver = resolver,
    labelsResolver = labelsResolver,
    fillResolver = fillResolver,
    screenReading = screenReading,
)
