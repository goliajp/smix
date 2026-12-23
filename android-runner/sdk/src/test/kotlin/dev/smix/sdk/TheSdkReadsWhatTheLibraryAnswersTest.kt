// Every JSON string the SDK takes from the library, read in the shape the
// library answers it. The library itself does not load on the host. The
// resolvers here read the tree as the core does, as one node, and take only
// the string the library answered: the core refuses a node written out again
// without the fields that hold a default.

package dev.smix.sdk

import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import kotlin.time.Duration

class TheSdkReadsWhatTheLibraryAnswersTest {
    private val core = Json { ignoreUnknownKeys = true }

    private fun matches(treeJson: String, selectorJson: String): List<A11yNode> {
        assertEquals("the tree reaches the core as the library answered it", libraryAnswer("tree"), treeJson)
        return core.decodeFromString(A11yNode.serializer(), treeJson).flatten().filter {
            selectorJson == """{"id":"${it.identifier}"}""" || selectorJson == """{"label":"${it.label}"}"""
        }
    }

    private val session = MockSession(systemPopupsJson = libraryAnswer("popups"))
    private val app = mockApp(
        session = session,
        resolver = { tree, selector -> matches(tree, selector).map { it.identifier.orEmpty() } },
        labelsResolver = { tree, selector -> matches(tree, selector).map { it.label.orEmpty() } },
    )

    @Test
    fun treeIsTheRootOfTheScreen() = runBlocking {
        val tree = app.tree()
        assertEquals("android.view.WindowRoot", tree.rawType)
        assertEquals(A11yRole.TEXT_FIELD, tree.findById("email_field")?.role)
        assertEquals(5, tree.flatten().size)
    }

    @Test
    fun tapNamesANodeOfTheTree() = runBlocking {
        app.tap(Selector.Label("Submit"), Duration.ZERO)
        assertEquals(listOf("submit_button"), session.tapByIdCalls)
    }

    @Test
    fun fillNamesANodeOfTheTree() = runBlocking {
        app.fill(Selector.Id("email_field"), "hello", Duration.ZERO)
        assertEquals(listOf("email_field"), session.tapByIdCalls)
        assertEquals(listOf("hello" to "email_field"), session.fillCalls.map { it.text to it.tappedId })
    }

    @Test
    fun findReadsTheTree() = runBlocking {
        val button = app.find(Selector.Id("submit_button"))
        button.toBeVisible(Duration.ZERO)
        button.toHaveLabel("Submit", Duration.ZERO)
        button.toHaveCount(1, Duration.ZERO)
    }

    @Test
    fun popupsAreRead() = runBlocking {
        val popup = app.systemPopups().single()
        assertEquals("alert", popup.type)
        assertEquals(listOf("allow", "deny"), popup.buttons.map { it.id })
        assertEquals("grants the camera permission", popup.buttons[0].outcomeHint)
        assertNull(popup.buttons[1].outcomeHint)
    }
}
