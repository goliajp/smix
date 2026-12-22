package dev.smix.probe

import android.view.View
import android.widget.AutoCompleteTextView
import android.widget.EditText
import android.widget.TextView
import androidx.compose.ui.semantics.SemanticsConfiguration
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.stateDescription
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What each of the three kinds of node the probe reads says of its state. */
class StateWordsTest {
    @Test
    fun `a View says its state unless it is a text field`() {
        assertEquals("3 of 5", stateOf("3 of 5") { false })
        assertNull("a field's state was taken", stateOf("half") { true })
        assertNull(stateOf("") { false })
        assertNull(stateOf(null) { false })
    }

    @Test
    fun `an EditText is a field whatever its input type, another View when it says so`() {
        // an EditText with no input type says it is no text editor
        assertTrue("a read-only EditText was no field", editsText(EditText::class.java) { false })
        assertTrue(editsText(AutoCompleteTextView::class.java) { false })
        assertFalse(editsText(TextView::class.java) { false })
        assertTrue("a View that edits text was no field", editsText(View::class.java) { true })
    }

    @Test
    fun `a hosted View's state is on its node`() {
        val n = interopNode(
            resourceId = "steps",
            contentDescription = null,
            text = null,
            hint = null,
            className = "com.example.Steps",
            layout = Bounds(0, 0, 10, 10),
            clip = Bounds(0, 0, 10, 10),
            placed = true,
            focused = false,
            enabled = true,
            children = emptyList(),
            stateDescription = "3 of 5",
        )
        assertEquals("3 of 5", n!!.stateDescription)
    }

    @Test
    fun `a virtual node says its state unless it is a field or a password`() {
        fun state(editable: Boolean = false, password: Boolean = false) = virtualNode(
            VirtualInfo(
                stateDescription = "half",
                editable = editable,
                password = password,
                inParent = Bounds(0, 0, 10, 10),
            ),
            0,
            0,
            Bounds(0, 0, 100, 100),
        )!!.stateDescription
        assertEquals("half", state())
        assertNull("an editable node's state was taken", state(editable = true))
        assertNull("a password node's state was taken", state(password = true))
    }

    @Test
    fun `a Compose node says the state its semantics carry`() {
        val said = SemanticsConfiguration().apply { stateDescription = "half" }
        assertTrue(said.contains(SemanticsProperties.StateDescription))
        assertEquals("half", said.stateDescription())
        assertNull(SemanticsConfiguration().stateDescription())
        assertNull(SemanticsConfiguration().apply { stateDescription = "" }.stateDescription())
    }
}
