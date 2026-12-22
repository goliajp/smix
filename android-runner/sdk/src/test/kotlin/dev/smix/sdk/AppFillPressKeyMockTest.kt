// App.fill / App.pressKey orchestration unit tests over the driving seam.

package dev.smix.sdk

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import uniffi.smix.DriveException
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds

class AppFillPressKeyMockTest {
    private val usernameSelector = Selector.Text(Pattern.Literal("Username"))

    @Test
    fun fillReturnsTheMatchedReadingWithDefaultReadArguments() = runBlocking {
        val matched = matchedRead(beforeChars = 7u, afterChars = 5u)
        val session = MockSession(fillResult = Result.success(matched))
        val app = appWithUsernameField(session)

        assertEquals(matched, app.fill(usernameSelector, "alice"))

        assertEquals(listOf("input-username"), session.tapByIdCalls)
        assertEquals(
            listOf(MockSession.FillCall("alice", tappedId = "input-username", reads = null, secret = false)),
            session.fillCalls,
        )
        assertTrue("a fill asks for no other typing", session.inputTextCalls.isEmpty())
    }

    @Test
    fun fillReturnsTheUnreadReading() = runBlocking {
        val read = TypedRead(
            readOutcome = "unread",
            why = "The field left before it could be read.",
            beforeChars = null,
            afterChars = null,
            masked = null,
            warning = null,
            focusJudged = "in",
            clearedBy = "select-delete",
        )
        val session = MockSession(fillResult = Result.success(read))
        val app = appWithUsernameField(session)

        assertEquals(read, app.fill(usernameSelector, "alice"))
    }

    @Test
    fun fillThrowsAssertionFailedWithRunnerDetailOnDiffers() = runBlocking {
        val detail = "Expected the field to read alice, but it read ALICE."
        val failure = DriveException.Transport(detail, "ASSERTION_FAILED", "app", null)
        val app = appWithUsernameField(MockSession(fillResult = Result.failure(failure)))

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

        val call = session.fillCalls.single()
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
        assertEquals(tappedId, session.fillCalls.single().tappedId)
    }

    @Test
    fun fillThrowsElementNotFoundOnFocusRefusal() = runBlocking {
        val failure = DriveException.Transport(
            "Keyboard focus stayed on other-field.", "ELEMENT_NOT_FOUND", "flow", null,
        )
        val app = appWithUsernameField(MockSession(fillResult = Result.failure(failure)))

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
        assertTrue(session.fillCalls.isEmpty())
    }

    @Test
    fun fillWaitsForAFieldThatComesLate() = runBlocking {
        val session = MockSession()
        val resolver = LateSelectorResolver("late", from = 3)
        val app = mockApp(session = session, resolver = resolver)

        app.fill(Selector.Id("late"), "alice", 2.seconds)

        assertEquals(3, resolver.calls)
        assertEquals(listOf("late"), session.tapByIdCalls)
        assertEquals("alice", session.fillCalls.single().text)
    }

    @Test
    fun fillRefusesTheFocusedSelectorBeforeAnyRequest() = runBlocking {
        val driver = MockDriver()
        val session = MockSession()
        val resolver = MockSelectorResolver().apply {
            registerHit(encodeSelectorJson(Selector.Focused), "email_field")
        }

        val refused = refusalOf(mockApp(driver = driver, session = session, resolver = resolver), Selector.Focused)

        assertEquals("fill names a field. To type where the keyboard focus is, use inputText", refused.message)
        assertEquals("""{"focused":true}""", refused.selectorJson)
        assertEquals(0, driver.treeCallCount)
        assertTrue(session.tapByIdCalls.isEmpty())
        assertTrue(session.fillCalls.isEmpty())
    }

    @Test
    fun fillRefusesAnElementWithoutAnIdentifierBeforeTheTap() = runBlocking {
        val session = MockSession()

        val refused = refusalOf(appWithUsernameField(session, id = ""), usernameSelector)

        assertEquals(
            "fill: the element that matched has no identifier, and this binding names a field " +
                "by its identifier. To type where the keyboard focus is, use inputText",
            refused.message,
        )
        assertEquals(encodeSelectorJson(usernameSelector), refused.selectorJson)
        assertTrue(session.tapByIdCalls.isEmpty())
        assertTrue(session.fillCalls.isEmpty())
    }

    @Test
    fun aSecretFillLeavesTheSelectorOutOfItsMessage() = runBlocking {
        val app = appWithUsernameField(MockSession(tapByIdResult = false))

        val refused = assertThrows(ExpectationFailure::class.java) {
            runBlocking { app.fill(usernameSelector, "hello", secret = true, timeout = Duration.ZERO) }
        }

        assertEquals(
            "fill: the element was found in the tree and the runner did not find it in its last look, also when its time past the timeout ran out after that look; nothing was typed",
            refused.message,
        )
    }

    @Test
    fun fillFillsNothingWhenTheRunnerDidNotTapTheElement() = runBlocking {
        val session = MockSession(tapByIdResult = false)

        val refused = refusalOf(appWithUsernameField(session), usernameSelector)

        assertEquals(
            """fill: {"text":"Username"} was found in the tree and the runner did not find it in its last look, also when its time past the timeout ran out after that look; nothing was typed""",
            refused.message,
        )
        assertEquals(encodeSelectorJson(usernameSelector), refused.selectorJson)
        assertEquals(listOf("input-username"), session.tapByIdCalls)
        assertTrue(session.fillCalls.isEmpty())
    }

    @Test
    fun aRefusalOfTheFillResolverEndsTheLookBeforeTheTap() = runBlocking {
        val driver = MockDriver()
        val session = MockSession()
        val refusal = DriveException.Transport("refused", "ELEMENT_NOT_FOUND", "flow", null)
        val asked = mutableListOf<Pair<String, Boolean>>()
        val app = mockApp(driver = driver, session = session, fillResolver = { _, selector, secret ->
            asked.add(selector to secret)
            throw refusal
        })

        val thrown = assertThrows(DriveException.Transport::class.java) {
            runBlocking { app.fill(usernameSelector, "alice", timeout = 30.seconds, secret = true) }
        }

        assertEquals("refused", thrown.detail)
        assertEquals(listOf(encodeSelectorJson(usernameSelector) to true), asked)
        assertEquals(1, driver.treeCallCount)
        assertTrue(session.tapByIdCalls.isEmpty())
        assertTrue(session.fillCalls.isEmpty())
    }

    @Test
    fun jsonThatCannotBeReadIsToldAsForATap() = runBlocking {
        val unread: () -> Nothing = { throw IllegalArgumentException("invalid tree JSON: x") }
        val app = mockApp(resolver = { _, _ -> unread() }, fillResolver = { _, _, _ -> unread() })

        val thrown = assertThrows(ExpectationFailure::class.java) {
            runBlocking { app.fill(usernameSelector, "alice", Duration.ZERO) }
        }

        assertEquals(FailureCode.DRIVER_ERROR, thrown.code)
        assertEquals("FFI resolveSelector raised: invalid tree JSON: x", thrown.message)
    }

    @Test
    fun aResolverWithoutAFillResolverFailsTheFillAlone() = runBlocking {
        val driver = MockDriver()
        val session = MockSession()
        val resolver = MockSelectorResolver().apply {
            registerHit(encodeSelectorJson(usernameSelector), "a")
        }
        val app = mockApp(driver = driver, session = session, resolver = resolver, fillResolver = null)

        val thrown = assertThrows(IllegalStateException::class.java) {
            runBlocking { app.fill(usernameSelector, "alice") }
        }

        assertEquals(
            "fill: this App was given a resolver and no fillResolver. Pass fillResolver to " +
                "Smix.launchApp: a FillResolver of your own beside your resolver, or neither to use " +
                "the library's",
            thrown.message,
        )
        assertEquals(0, driver.treeCallCount)
        app.tap(usernameSelector)
        app.inputText("alice")
        assertEquals(listOf("a"), session.tapByIdCalls)
        assertEquals(1, session.inputTextCalls.size)
    }

    @Test
    fun theLibrarysFillResolverGoesWithTheLibrarysResolverOnly() {
        assertSame(DefaultFfiFillResolver, fillResolverBeside(DefaultFfiResolver))
        assertNull(fillResolverBeside(MockSelectorResolver()))
    }

    @Test
    fun inputTextNamesNoElementAndReturnsTheReading() = runBlocking {
        val matched = matchedRead(beforeChars = 5u, afterChars = 10u)
        val session = MockSession(inputTextResult = Result.success(matched))
        val app = mockApp(session = session)

        assertEquals(matched, app.inputText("-more"))
        app.inputText("-more", reads = "HELD-MORE", secret = true)

        assertEquals(
            listOf(
                MockSession.InputTextCall("-more", reads = null, secret = false, tappedId = null),
                MockSession.InputTextCall("-more", reads = "HELD-MORE", secret = true, tappedId = null),
            ),
            session.inputTextCalls,
        )
        assertTrue(session.tapByIdCalls.isEmpty())
        assertTrue(session.fillCalls.isEmpty())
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
            "fill must NOT fire on resolve failure",
            session.fillCalls.isEmpty(),
        )
        assertTrue(
            "tapById must NOT fire on resolve failure",
            session.tapByIdCalls.isEmpty(),
        )
    }

    private suspend fun refusalOf(app: App, selector: Selector): ExpectationFailure {
        try {
            app.fill(selector, "alice", Duration.ZERO)
        } catch (e: ExpectationFailure) {
            assertEquals(FailureCode.ELEMENT_NOT_FOUND, e.code)
            return e
        }
        throw AssertionError("fill must refuse")
    }

    private fun appWithUsernameField(session: MockSession, id: String = "input-username"): App {
        val field = A11yNode(
            rawType = "textField",
            role = A11yRole.TEXT_FIELD,
            identifier = id,
            label = "Username",
            bounds = Rect(50.0, 200.0, 200.0, 40.0),
            enabled = true,
            visible = true,
        )
        val tree = MockDriver.emptyTree().copy(children = listOf(field))
        val resolver = MockSelectorResolver().apply {
            registerHit(encodeSelectorJson(usernameSelector), id)
        }
        return mockApp(tree = tree, session = session, resolver = resolver)
    }
}
