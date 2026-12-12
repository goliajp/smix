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
}
