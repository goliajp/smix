// App.tap orchestration unit tests over the driving seam.
//
// Verifies App logic: driver.tree() → SelectorResolver → session.tapById,
// plus the .notFound / resolver-error failure shapes. Injects in-memory
// MockDriver/MockSession — JVM-only, no JNA init, no libuniffi_smix.so.
// Driving-wire correctness is the C8 Rust wiremock's job.

package dev.smix.sdk

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds

class AppTapMockTest {

    // MARK: - .notFound path

    @Test
    fun tapByIdEmptyTreeThrowsNotFound() = runBlocking {
        val app = mockApp(resolver = MockSelectorResolver())  // returns [] for everything
        try {
            app.tap(Selector.Id("btn-missing"), Duration.ZERO)
            fail("empty resolver result must yield ELEMENT_NOT_FOUND")
        } catch (e: ExpectationFailure) {
            assertEquals(FailureCode.ELEMENT_NOT_FOUND, e.code)
            assertFalse("suggestions must populate for AI agent", e.suggestions.isEmpty())
            assertFalse(e.visibleElements.isEmpty())
        }
    }

    @Test
    fun tapByTextAbsentThrowsNotFound() = runBlocking {
        val app = mockApp(resolver = MockSelectorResolver())
        try {
            app.tap(Selector.Text(Pattern.Literal("Nope")), Duration.ZERO)
            fail("text miss must yield ELEMENT_NOT_FOUND")
        } catch (e: ExpectationFailure) {
            assertEquals(FailureCode.ELEMENT_NOT_FOUND, e.code)
        }
    }

    // MARK: - Hit path

    @Test
    fun tapByIdHitTapsById() = runBlocking {
        val button = A11yNode(
            rawType = "button",
            role = A11yRole.BUTTON,
            identifier = "btn-login",
            label = "Sign In",
            bounds = Rect(100.0, 200.0, 80.0, 40.0),
            enabled = true,
            visible = true,
        )
        val root = A11yNode(
            rawType = "other",
            bounds = Rect(0.0, 0.0, 393.0, 852.0),
            enabled = true,
            visible = true,
            children = listOf(button),
        )
        val session = MockSession()
        val resolver = MockSelectorResolver().apply {
            registerHit("""{"id":"btn-login"}""", "btn-login")
        }
        val app = mockApp(tree = root, session = session, resolver = resolver)

        app.tap(Selector.Id("btn-login"))

        assertEquals("resolved id tapped exactly once", listOf("btn-login"), session.tapByIdCalls)
    }

    @Test
    fun tapByLabelHitTapsById() = runBlocking {
        val button = A11yNode(
            rawType = "button",
            role = A11yRole.BUTTON,
            identifier = "btn-foo",
            label = "Submit",
            bounds = Rect(50.0, 600.0, 100.0, 50.0),
            enabled = true,
            visible = true,
        )
        val root = A11yNode(
            rawType = "other",
            bounds = Rect(0.0, 0.0, 393.0, 852.0),
            enabled = true,
            visible = true,
            children = listOf(button),
        )
        val session = MockSession()
        val resolver = MockSelectorResolver().apply {
            registerHit("""{"label":"Submit"}""", "btn-foo")
        }
        val app = mockApp(tree = root, session = session, resolver = resolver)

        app.tap(Selector.Label("Submit"))
        assertEquals(listOf("btn-foo"), session.tapByIdCalls)
    }

    @Test
    fun tapPassesEncodedSelectorJsonToResolver() = runBlocking {
        val resolver = MockSelectorResolver()  // returns []
        val app = mockApp(resolver = resolver)

        try {
            app.tap(Selector.Id("btn-x"), Duration.ZERO)
        } catch (_: ExpectationFailure) { /* expected */ }

        assertEquals(1, resolver.calls.size)
        val (_, sel) = resolver.calls[0]
        // selectorJson must equal what encodeSelectorJson produces — the
        // Rust-compatible untagged shape `{"id":"btn-x"}`.
        assertEquals("""{"id":"btn-x"}""", sel)
    }

    @Test
    fun tapResolverErrorYieldsUnknownCode() = runBlocking {
        val resolver = MockSelectorResolver().apply {
            throwOnNext = RuntimeException("simulated FFI parse error")
        }
        val app = mockApp(resolver = resolver)

        try {
            app.tap(Selector.Id("anything"))
            fail("resolver raise must surface as ExpectationFailure")
        } catch (e: ExpectationFailure) {
            assertEquals(FailureCode.DRIVER_ERROR, e.code)
            assertEquals("only a missing element is looked for again", 1, resolver.calls.size)
            assertTrue("message must include resolver error", e.message.contains("simulated FFI parse error"))
        }
    }

    // MARK: - Not tapped

    @Test
    fun tapRefusesAnElementWithoutAnIdentifierBeforeTheTap() = runBlocking {
        val session = MockSession()
        val resolver = MockSelectorResolver().apply { registerHit("""{"label":"Submit"}""", "") }

        val refused = refusalOf(mockApp(session = session, resolver = resolver), Selector.Label("Submit"))

        assertEquals(
            "tap: the element that matched has no identifier, and this binding taps by identifier",
            refused.message,
        )
        assertEquals("""{"label":"Submit"}""", refused.selectorJson)
        assertTrue(session.tapByIdCalls.isEmpty())
    }

    @Test
    fun tapThrowsWhenTheRunnerDidNotTapTheElement() = runBlocking {
        val session = MockSession(tapByIdResult = false)
        val resolver = MockSelectorResolver().apply { registerHit("""{"label":"Submit"}""", "submit_button") }

        val refused = refusalOf(mockApp(session = session, resolver = resolver), Selector.Label("Submit"))

        assertEquals(
            """tap: {"label":"Submit"} was found in the tree and the runner did not find it in its last look, also when its time past the timeout ran out after that look""",
            refused.message,
        )
        assertEquals("""{"label":"Submit"}""", refused.selectorJson)
        assertEquals(listOf("submit_button"), session.tapByIdCalls)
    }

    private suspend fun refusalOf(app: App, selector: Selector): ExpectationFailure {
        try {
            app.tap(selector, Duration.ZERO)
        } catch (e: ExpectationFailure) {
            assertEquals(FailureCode.ELEMENT_NOT_FOUND, e.code)
            return e
        }
        throw AssertionError("tap must refuse")
    }

    // MARK: - How long it looks

    @Test
    fun tapWithZeroLooksOnceAndTapsNothing() = runBlocking {
        val session = MockSession()
        val resolver = LateSelectorResolver("late", from = 3)
        val app = mockApp(session = session, resolver = resolver)
        try {
            app.tap(Selector.Id("late"), Duration.ZERO)
            fail("a target that is not there is a failure")
        } catch (e: ExpectationFailure) {
            assertEquals(FailureCode.ELEMENT_NOT_FOUND, e.code)
        }
        assertEquals(1, resolver.calls)
        assertEquals(emptyList<String>(), session.tapByIdCalls)
    }

    @Test
    fun tapWaitsForATargetThatComesLate() = runBlocking {
        val session = MockSession()
        val resolver = LateSelectorResolver("late", from = 3)
        val app = mockApp(session = session, resolver = resolver)

        app.tap(Selector.Id("late"), 2.seconds)

        assertEquals(3, resolver.calls)
        assertEquals(listOf("late"), session.tapByIdCalls)
    }

    // MARK: - Lifecycle

    @Test
    fun relaunchDelegatesToSession() = runBlocking {
        val session = MockSession()
        val app = mockApp(session = session)
        app.relaunch()
        assertEquals(1, session.relaunchAppCalls)
    }

    @Test
    fun terminateDelegatesToSession() = runBlocking {
        val session = MockSession()
        val app = mockApp(session = session)
        app.terminate()
        assertEquals(1, session.terminateAppCalls)
    }

    // MARK: - tree() sense

    @Test
    fun treeReturnsDecodedSnapshotFromDriver() = runBlocking {
        val snapshot = A11yNode(
            rawType = "other",
            identifier = "root",
            bounds = Rect(0.0, 0.0, 1.0, 1.0),
            visible = true,
            children = emptyList(),
        )
        val app = mockApp(tree = snapshot)
        val tree = app.tree()
        assertEquals(snapshot, tree)
    }
}
