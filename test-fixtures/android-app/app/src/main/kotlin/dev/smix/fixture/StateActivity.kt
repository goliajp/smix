package dev.smix.fixture

import android.os.Bundle
import android.widget.CheckBox
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Button
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView

/// Controls whose state a selector can ask about, each of a kind an app
/// builds it with: three Compose tabs (`selectable` as `Role.Tab`, Info
/// selected), a Compose `selectable` that is not a tab (checked), a
/// Compose switch (off), a disabled Compose button, and two hosted Views —
/// a CheckBox that starts checked and a TextView marked selected.
class StateActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            var tab by remember { mutableStateOf("info") }
            var on by remember { mutableStateOf(false) }
            // clear of the status bar, which would take a tap on the tabs
            Column(modifier = Modifier.safeDrawingPadding().semantics { testTagsAsResourceId = true }) {
                Row {
                    for (name in listOf("info", "logs", "device")) {
                        Text(
                            name,
                            modifier = Modifier.padding(16.dp)
                                .selectable(selected = tab == name, role = Role.Tab, onClick = { tab = name })
                                .testTag("state_tab_$name"),
                        )
                    }
                }
                // selectable but not a tab: accessibility calls this checked
                Text(
                    "radio",
                    modifier = Modifier.padding(16.dp)
                        .selectable(selected = true, onClick = {})
                        .testTag("state_cradio"),
                )
                Switch(checked = on, onCheckedChange = { on = it }, modifier = Modifier.testTag("state_cswitch"))
                Button(onClick = {}, enabled = false, modifier = Modifier.testTag("state_cdisabled")) { Text("disabled") }
                AndroidView(
                    factory = { ctx ->
                        CheckBox(ctx).apply {
                            id = R.id.state_vcheck
                            text = "view check"
                            isChecked = true
                        }
                    },
                    modifier = Modifier.fillMaxWidth().height(56.dp),
                )
                AndroidView(
                    factory = { ctx ->
                        TextView(ctx).apply {
                            id = R.id.state_vselected
                            text = "view selected"
                            isSelected = true
                        }
                    },
                    modifier = Modifier.fillMaxWidth().height(56.dp),
                )
            }
        }
    }
}
