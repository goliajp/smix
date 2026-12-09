package dev.smix.fixture

import android.os.Bundle
import android.view.View
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView

/// Elements whose text or content description runs over several lines,
/// and a button, its text two lines too, that takes them all away. Four
/// of a kind an app builds them with: a Compose text, a Compose element
/// described in words, a hosted TextView and a hosted View described in
/// words. `lines_status` is the app's own word on whether they are on
/// screen.
class LinesActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            var shown by remember { mutableStateOf(true) }
            Column(modifier = Modifier.safeDrawingPadding().semantics { testTagsAsResourceId = true }) {
                Text(
                    if (shown) "lines shown" else "lines removed",
                    modifier = Modifier.padding(16.dp).testTag("lines_status"),
                )
                Button(onClick = { shown = false }, modifier = Modifier.testTag("lines_remove")) {
                    Text(REMOVE)
                }
                if (shown) {
                    Text(PLAIN, modifier = Modifier.padding(16.dp))
                    Box(
                        modifier = Modifier.fillMaxWidth().height(56.dp)
                            .semantics { contentDescription = DESCRIBED },
                    )
                    AndroidView(
                        factory = { ctx -> TextView(ctx).apply { text = VIEW_TEXT } },
                        modifier = Modifier.fillMaxWidth().height(72.dp),
                    )
                    AndroidView(
                        factory = { ctx ->
                            View(ctx).apply {
                                contentDescription = VIEW_DESCRIBED
                                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_YES
                            }
                        },
                        modifier = Modifier.fillMaxWidth().height(56.dp),
                    )
                }
            }
        }
    }

    companion object {
        const val PLAIN = "Clockwise: In (+1)\nCounter-clockwise: Out (-1)\nTrigger point: Feet"
        const val DESCRIBED = "Described: first\nDescribed: second"
        const val VIEW_TEXT = "View: upper\nView: lower"
        const val VIEW_DESCRIBED = "Marked: above\nMarked: below"
        const val REMOVE = "Remove\nthe lines"
    }
}
