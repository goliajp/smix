package dev.smix.fixture

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Text
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.viewinterop.AndroidView

/** The chart of [VirtualActivity] inside Compose, between two nodes of Compose's own. */
class VirtualComposeActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            Column(Modifier.safeDrawingPadding().semantics { testTagsAsResourceId = true }) {
                Text("virtual nodes in Compose", Modifier.testTag("virtual_compose_title"))
                AndroidView(factory = ::virtualContent, modifier = Modifier.testTag("virtual_compose_host"))
                Text("below the chart", Modifier.testTag("virtual_compose_below"))
            }
        }
    }
}
