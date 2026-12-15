// App.fill / App.pressKey orchestration unit tests over the driving seam.

package dev.smix.sdk

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import uniffi.smix.DriveException
import uniffi.smix.TypedReadFfi
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds

class AppFillPressKeyMockTest {
    private val usernameSelector = Selector.Text(Pattern.Literal("Username"))

    @Test
    fun fillReturnsOnMatchedWithDefaultReadArguments() = runBlocking {
        val session = MockSession()
        val app = appWithUsernameField(session)

        app.fill(usernameSelector, "alice")

        assertEquals(listOf("input-username"), session.tapByIdCalls)
        val call = session.inputTextCalls.single()
        assertEquals("alice", call.text)
        assertNull(call.reads)
        assertFalse(call.secret)
    }

    @Test
    fun fillReturnsOnUnread() = runBlocking {
        val read = TypedReadFfi(
            readOutcome = "unread",
            why = "The field left before it could be read.",
            beforeChars = null,
            afterChars = null,
            masked = null,
            warning = null,
            focusJudged = "in",
        )
        val session = MockSession(inputTextResult = Result.success(read))
        val app = appWithUsernameField(session)

        app.fill(usernameSelector, "alice")

        assertEquals("alice", session.inputTextCalls.single().text)
    }

    @Test
    fun fillThrowsAssertionFailedWithRunnerDetailOnDiffers() = runBlocking {
        val detail = "Expected the field to read alice, but it read ALICE."
        val failure = DriveException.Transport(detail, "ASSERTION_FAILED", "app", null)
        val app = appWithUsernameField(MockSession(inputTextResult = Result.failure(failure)))

        try {
            app.fill(usernameSelector, "alice")
            fail("fill must throw when the field reads other text")
        } catch (e: DriveException.Transport) {
            assertEquals("ASSERTION_FAILED", e.code)
            assertEquals(detail, e.detail)
        }
    }

    @Test
    fun fillForwardsExplicitReadsAndSecret() = runBlocking {
        val session = MockSession()
        val app = appWithUsernameField(session)

        app.fill(usernameSelector, "alice", reads = "ALICE", secret = true)

        val call = session.inputTextCalls.single()
        assertEquals("alice", call.text)
        assertEquals("ALICE", call.reads)
        assertTrue(call.secret)
    }

    @Test
    fun fillForwardsTheExactNonEmptyTappedId() = runBlocking {
        val session = MockSession()
        val app = appWithUsernameField(session)

        app.fill(usernameSelector, "alice")

        val tappedId = session.tapByIdCalls.single()
        assertTrue(tappedId.isNotEmpty())
        assertEquals(tappedId, session.inputTextCalls.single().tappedId)
    }

    @Test
    fun fillThrowsElementNotFoundOnFocusRefusal() = runBlocking {
        val failure = DriveException.Transport(
            "Keyboard focus stayed on other-field.", "ELEMENT_NOT_FOUND", "flow", null,
        )
        val app = appWithUsernameField(MockSession(inputTextResult = Result.failure(failure)))

        try {
            app.fill(usernameSelector, "alice")
            fail("fill must throw when the runner refuses to type outside the tapped element")
        } catch (e: DriveException.Transport) {
            assertEquals("ELEMENT_NOT_FOUND", e.code)
        }
    }

    @Test
    fun fillWithZeroLooksOnceAndTypesNothing() = runBlocking {
        val session = MockSession()
        val resolver = LateSelectorResolver("late", from = 3)
        val app = mockApp(session = session, resolver = resolver)
        try {
            app.fill(Selector.Id("late"), "alice", Duration.ZERO)
            fail("a field that is not there is a failure")
        } catch (e: ExpectationFailure) {
            assertEquals(FailureCode.ELEMENT_NOT_FOUND, e.code)
        }
        assertEquals(1, resolver.calls)
        assertEquals(emptyList<String>(), session.tapByIdCalls)
        assertTrue(session.inputTextCalls.isEmpty())
    }

    @Test
    fun fillWaitsForAFieldThatComesLate() = runBlocking {
        val session = MockSession()
        val resolver = LateSelectorResolver("late", from = 3)
        val app = mockApp(session = session, resolver = resolver)

        app.fill(Selector.Id("late"), "alice", 2.seconds)

        assertEquals(3, resolver.calls)
        assertEquals(listOf("late"), session.tapByIdCalls)
        assertEquals("alice", session.inputTextCalls.single().text)
    }

    @Test
    fun pressKeyDelegatesToSessionWithWireName() = runBlocking {
        val session = MockSession()
        val app = mockApp(session = session)

        app.pressKey(KeyName.RETURN)
        app.pressKey(KeyName.DELETE)
        app.pressKey(KeyName.ENTER)

        // wireName: camelCase, and ENTER maps to "return".
        assertEquals(listOf("return", "delete", "return"), session.pressKeyCalls)
    }

    // a television's refusal of a swipe tells a Kotlin caller to write
    // app.pressKey(KeyName.ARROW_DOWN)
    @Test
    fun theArrowARefusalNamesIsAKeyPressThatCompiles() = runBlocking {
        val session = MockSession()
        val app = mockApp(session = session)

        app.pressKey(KeyName.ARROW_UP)
        app.pressKey(KeyName.ARROW_DOWN)
        app.pressKey(KeyName.ARROW_LEFT)
        app.pressKey(KeyName.ARROW_RIGHT)

        assertEquals(
            listOf("arrowUp", "arrowDown", "arrowLeft", "arrowRight"),
            session.pressKeyCalls,
        )
    }

    @Test
    fun theDeviceButtonsGoOutUnderTheirWireNames() = runBlocking {
        val session = MockSession()
        val app = mockApp(session = session)

        app.pressKey(KeyName.HOME)
        app.pressKey(KeyName.LOCK)
        app.pressKey(KeyName.VOLUME_UP)
        app.pressKey(KeyName.VOLUME_DOWN)
        app.pressKey(KeyName.BACK)

        assertEquals(
            listOf("home", "lock", "volumeUp", "volumeDown", "back"),
            session.pressKeyCalls,
        )
        assertEquals(15, KeyName.values().size)
    }

    @Test
    fun fillFailureSurfacesAsExpectationFailure() = runBlocking {
        val session = MockSession()
        val app = mockApp(session = session, resolver = MockSelectorResolver())  // returns []
        try {
            app.fill(Selector.Id("missing"), "text", Duration.ZERO)
            fail("fill with missing selector must throw ExpectationFailure.ELEMENT_NOT_FOUND")
        } catch (e: ExpectationFailure) {
            assertEquals(FailureCode.ELEMENT_NOT_FOUND, e.code)
        }
        assertTrue(
            "inputText must NOT fire on resolve failure",
            session.inputTextCalls.isEmpty(),
        )
        assertTrue(
            "tapById must NOT fire on resolve failure",
            session.tapByIdCalls.isEmpty(),
        )
    }

    private fun appWithUsernameField(session: MockSession): App {
        val field = A11yNode(
            rawType = "textField",
            role = A11yRole.TEXT_FIELD,
            identifier = "input-username",
            label = "Username",
            bounds = Rect(50.0, 200.0, 200.0, 40.0),
            enabled = true,
            visible = true,
        )
        val tree = MockDriver.emptyTree().copy(children = listOf(field))
        val resolver = MockSelectorResolver().apply {
            registerHit(encodeSelectorJson(usernameSelector), "input-username")
        }
        return mockApp(tree = tree, session = session, resolver = resolver)
    }
}
