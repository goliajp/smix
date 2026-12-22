package dev.smix.fixture

import android.os.Bundle
import android.text.InputType
import android.widget.AutoCompleteTextView
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.Switch
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView

/// Controls that say their state in words, and fields that must not.
///
/// Compose: a row that is on or off, one whose state is "half", a "Wi-Fi"
/// row whose state is "On", and an empty field that is off. Hosted Views: a
/// Switch and a CheckBox with the words the system gives them, a View whose
/// state is "3 of 5", an EditText that says "half", and one with no input
/// type that says "closed", as the field of a drop-down does. Then a form
/// with a drop-down that only opens a list beside one EditText, and one with
/// an EditText above a Compose field.
class StateWordsActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            var on by remember { mutableStateOf(false) }
            Column(modifier = Modifier.safeDrawingPadding().semantics { testTagsAsResourceId = true }) {
                Text(
                    "toggle",
                    modifier = Modifier.padding(12.dp)
                        .toggleable(value = on, onValueChange = { on = it })
                        .testTag("words_ctoggle"),
                )
                Text(
                    "progress",
                    modifier = Modifier.padding(12.dp)
                        .semantics { stateDescription = "half" }
                        .testTag("words_chalf"),
                )
                Text(
                    "Wi-Fi",
                    modifier = Modifier.fillMaxWidth()
                        .clickable {}
                        .semantics { stateDescription = "On" }
                        .padding(12.dp),
                )
                BasicTextField(
                    value = "",
                    onValueChange = {},
                    enabled = false,
                    modifier = Modifier.fillMaxWidth().height(32.dp).testTag("words_coff"),
                )
                AndroidView(
                    factory = { ctx ->
                        LinearLayout(ctx).apply {
                            orientation = LinearLayout.VERTICAL
                            addView(Switch(ctx).apply { id = R.id.words_switch; text = "switch"; isChecked = true })
                            addView(CheckBox(ctx).apply { id = R.id.words_check; text = "check" })
                            addView(Steps(ctx).apply { id = R.id.words_steps })
                            addView(EditText(ctx).apply { id = R.id.words_field; stateDescription = "half" })
                            addView(
                                EditText(ctx).apply {
                                    id = R.id.words_field_no_input
                                    inputType = InputType.TYPE_NULL
                                    stateDescription = "closed"
                                },
                            )
                            addView(
                                LinearLayout(ctx).apply {
                                    id = R.id.words_form
                                    orientation = LinearLayout.VERTICAL
                                    addView(
                                        AutoCompleteTextView(ctx).apply {
                                            id = R.id.words_form_pick
                                            inputType = InputType.TYPE_NULL
                                            setText("Japan")
                                        },
                                    )
                                    addView(EditText(ctx).apply { id = R.id.words_form_field })
                                },
                            )
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                )
                var typed by remember { mutableStateOf("") }
                Column(modifier = Modifier.fillMaxWidth().testTag("words_both")) {
                    AndroidView(
                        factory = { ctx -> EditText(ctx).apply { id = R.id.words_both_native } },
                        modifier = Modifier.fillMaxWidth(),
                    )
                    BasicTextField(
                        value = typed,
                        onValueChange = { typed = it },
                        modifier = Modifier.fillMaxWidth().height(48.dp).testTag("words_both_compose"),
                    )
                }
            }
        }
    }

    private class Steps(ctx: android.content.Context) : TextView(ctx) {
        init {
            text = "steps"
            stateDescription = "3 of 5"
        }
    }
}
