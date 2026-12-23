// When a look for a target ends: by when the last look began, never by
// when it answered.

package dev.smix.sdk

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource
import uniffi.smix.DriveException

/** Answers its first look only after [firstTakesMs], without [id]; every later look has it. */
private class SlowFirstLook(private val id: String, private val firstTakesMs: Long) :
    SelectorResolver, LabelResolver {
    var calls: Int = 0
        private set

    override fun resolve(treeJson: String, selectorJson: String): List<String> {
        calls++
        if (calls > 1) return listOf(id)
        Thread.sleep(firstTakesMs)
        return emptyList()
    }
}

class HowLongALookLastsTest {
    private val target = Selector.Id("late")
    private val screen = A11yNode(
        rawType = "button",
        identifier = "late",
        bounds = Rect(0.0, 0.0, 10.0, 10.0),
        enabled = true,
        visible = true,
    )
    private val timeout = 300.milliseconds
    private val slow = SlowFirstLook("late", firstTakesMs = 400)

    private fun failureOf(act: suspend () -> Unit): ExpectationFailure = runBlocking {
        try {
            act()
        } catch (e: ExpectationFailure) {
            return@runBlocking e
        }
        throw AssertionError("a target that is not there is a failure")
    }

    @Test
    fun tapLooksAgainAfterALookThatOutlastedTheTimeout() = runBlocking {
        val session = MockSession()
        mockApp(session = session, resolver = slow).tap(target, timeout)
        assertEquals(2, slow.calls)
        assertEquals(listOf("late"), session.tapByIdCalls)
    }

    @Test
    fun toBeVisibleLooksAgainAfterALookThatOutlastedTheTimeout() = runBlocking {
        mockApp(tree = screen, resolver = slow).find(target).toBeVisible(timeout)
        assertEquals(2, slow.calls)
    }

    @Test
    fun toHaveCountLooksAgainAfterALookThatOutlastedTheTimeout() = runBlocking {
        mockApp(labelsResolver = slow).find(target).toHaveCount(1, timeout)
        assertEquals(2, slow.calls)
    }

    @Test(timeout = 20_000)
    fun tapGivesUpOnATargetThatNeverComes() {
        val session = MockSession()
        val resolver = MockSelectorResolver()
        val app = mockApp(session = session, resolver = resolver)
        val began = TimeSource.Monotonic.markNow()

        val failure = failureOf { app.tap(target, timeout) }

        val took = began.elapsedNow()
        assertEquals(FailureCode.ELEMENT_NOT_FOUND, failure.code)
        assertTrue("looked ${resolver.calls.size} times", resolver.calls.size > 1)
        assertEquals(emptyList<String>(), session.tapByIdCalls)
        assertTrue("took $took", took >= timeout && took < 3.seconds)
    }

    @Test(timeout = 20_000)
    fun aZeroOrNegativeTimeoutLooksOnce() {
        for (none in listOf(Duration.ZERO, (-1).seconds)) {
            val resolver = MockSelectorResolver()
            val labels = MockLabelsResolver()
            val app = mockApp(resolver = resolver, labelsResolver = labels)
            failureOf { app.tap(target, none) }
            assertEquals("tap with $none", 1, resolver.calls.size)
            failureOf { app.find(target).toBeVisible(none) }
            assertEquals("toBeVisible with $none", 2, resolver.calls.size)
            failureOf { app.find(target).toHaveCount(1, none) }
            assertEquals("toHaveCount with $none", 1, labels.calls.size)
        }
    }

    // the runner is told what is left of the timeout after the tree look

    private val act: List<Pair<String, suspend App.(Duration?) -> Unit>> = listOf(
        "tap" to { t -> if (t == null) tap(target) else tap(target, t) },
        "fill" to { t -> if (t == null) fill(target, "hello") else fill(target, "hello", t) },
    )

    private fun boundGiven(
        act: suspend App.(Duration?) -> Unit,
        timeout: Duration?,
        treeTakes: Duration,
    ): Duration = runBlocking {
        val session = MockSession()
        val app = mockApp(
            driver = MockDriver(treeResult = screen, treeTakes = treeTakes),
            session = session,
            resolver = LateSelectorResolver("late", from = 1),
        )
        app.act(timeout)
        assertEquals(listOf("late"), session.tapByIdCalls)
        session.tapByIdBounds.single()
    }

    @Test
    fun aTapGivesTheRunnerWhatIsLeftAfterTheTreeLook() {
        for ((name, act) in act) {
            val bound = boundGiven(act, 2000.milliseconds, treeTakes = 1200.milliseconds)
            assertTrue("$name: $bound", bound in 700.milliseconds..800.milliseconds)
        }
    }

    @Test
    fun aTreeLookThatTookTheWholeTimeoutLeavesZero() {
        for ((name, act) in act) {
            assertEquals(name, Duration.ZERO, boundGiven(act, 2000.milliseconds, treeTakes = 2000.milliseconds))
        }
    }

    @Test
    fun aZeroTimeoutGivesZero() {
        for ((name, act) in act) {
            assertEquals(name, Duration.ZERO, boundGiven(act, Duration.ZERO, treeTakes = Duration.ZERO))
        }
    }

    @Test
    fun aHugeTimeoutGivesTheLongestLookTheRunnerTakes() {
        for ((name, act) in act) {
            for (huge in listOf(Duration.INFINITE, 600.seconds)) {
                val bound = boundGiven(act, huge, treeTakes = Duration.ZERO)
                assertEquals("$name with $huge", TargetLook.tapByIdBoundMax, bound)
            }
        }
    }

    @Test
    fun aNegativeBoundIsRefusedByName() {
        val thrown = assertThrows(DriveException.Transport::class.java) { lookBoundMs((-1).milliseconds) }
        assertEquals("tapById: lookFor -1ms is negative", thrown.detail)
        assertEquals(null, thrown.code)
        assertEquals("flow", thrown.whose)
        assertEquals(750uL, lookBoundMs(750.milliseconds))
    }

    @Test
    fun noTimeoutGivesWhatIsLeftOfTheUsualLook() {
        for ((name, act) in act) {
            val bound = boundGiven(act, null, treeTakes = Duration.ZERO)
            assertTrue("$name: $bound", bound > Duration.ZERO && bound <= TargetLook.usual)
        }
    }
}
