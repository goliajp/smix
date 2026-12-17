package dev.smix.fixture

import android.annotation.SuppressLint
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.widget.Button
import android.widget.CheckBox
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView

/// One control of each way an app takes a tap, each counting its own
/// clicks, so a gate can tell which of them a touch of a given length is
/// a click to: a View button, a plain View with a click listener, a check
/// box, a Compose button, `clickable`, `detectTapGestures`, a
/// `combinedClickable` that also takes long presses, and a button in a
/// web page, and one that takes a double tap apart from a single one.
/// Below the web button the page has an input and a text area, and
/// `web_mirror` shows what its script reads from the input.
/// `press_counts` reads them all at once.
class PressActivity : ComponentActivity() {
    @OptIn(ExperimentalFoundationApi::class)
    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            val names = listOf("vbtn", "vview", "vcheck", "cbtn", "cclick", "ctap", "ccombined", "clong", "web", "csingle", "cdouble")
            val counts = remember { names.associateWith { mutableIntStateOf(0) } }
            fun bump(name: String) { counts.getValue(name).intValue++ }
            Column(modifier = Modifier.semantics { testTagsAsResourceId = true }) {
                Text(
                    names.joinToString(" ") { "$it ${counts.getValue(it).intValue}" },
                    modifier = Modifier.testTag("press_counts"),
                )
                AndroidView(
                    factory = { ctx -> Button(ctx).apply { text = "view button"; setOnClickListener { bump("vbtn") } } },
                    modifier = Modifier.fillMaxWidth().height(56.dp).testTag("press_vbtn"),
                )
                AndroidView(
                    factory = { ctx -> TextView(ctx).apply { text = "plain view"; setOnClickListener { bump("vview") } } },
                    modifier = Modifier.fillMaxWidth().height(56.dp).testTag("press_vview"),
                )
                AndroidView(
                    factory = { ctx -> CheckBox(ctx).apply { text = "check box"; setOnCheckedChangeListener { _, _ -> bump("vcheck") } } },
                    modifier = Modifier.fillMaxWidth().height(56.dp).testTag("press_vcheck"),
                )
                androidx.compose.material3.Button(
                    onClick = { bump("cbtn") },
                    modifier = Modifier.fillMaxWidth().testTag("press_cbtn"),
                ) { Text("compose button") }
                Box(
                    modifier = Modifier.fillMaxWidth().height(56.dp).background(Color.LightGray)
                        .clickable { bump("cclick") }.testTag("press_cclick"),
                ) { Text("clickable", modifier = Modifier.padding(8.dp)) }
                Box(
                    modifier = Modifier.fillMaxWidth().height(56.dp).background(Color.Cyan)
                        .pointerInput(Unit) { detectTapGestures(onTap = { bump("ctap") }) }
                        .testTag("press_ctap"),
                ) { Text("tap gestures", modifier = Modifier.padding(8.dp)) }
                Box(
                    modifier = Modifier.fillMaxWidth().height(56.dp).background(Color.Yellow)
                        .combinedClickable(onLongClick = { bump("clong") }) { bump("ccombined") }
                        .testTag("press_ccombined"),
                ) { Text("combined clickable", modifier = Modifier.padding(8.dp)) }
                Box(
                    modifier = Modifier.fillMaxWidth().height(56.dp).background(Color.Magenta)
                        .combinedClickable(onDoubleClick = { bump("cdouble") }) { bump("csingle") }
                        .testTag("press_cdouble"),
                ) { Text("double tap", modifier = Modifier.padding(8.dp)) }
                AndroidView(
                    factory = { ctx ->
                        WebView(ctx).apply {
                            settings.javaScriptEnabled = true
                            addJavascriptInterface(
                                object {
                                    @JavascriptInterface
                                    fun clicked() { post { bump("web") } }
                                },
                                "smix",
                            )
                            loadDataWithBaseURL(null, WEB_PAGE, "text/html", null, null)
                        }
                    },
                    modifier = Modifier.fillMaxWidth().height(144.dp).testTag("press_web"),
                )
            }
        }
    }

    private companion object {
        // the centre of the page stays inside the button: that is where a
        // tap on `press_web` goes
        const val WEB_PAGE = """
<!doctype html><meta name="viewport" content="width=device-width, initial-scale=1">
<style>
body { margin: 0; font: 13px/16px sans-serif }
button { display: block; width: 100%; height: 80px; font-size: 24px }
input, textarea { display: block; box-sizing: border-box; width: 100%; height: 24px; padding: 2px; font: inherit }
</style>
<button onclick="smix.clicked()">web button</button>
<input id="web_input" placeholder="web ph" oninput="web_mirror.textContent = 'input: ' + value">
<textarea id="web_area"></textarea>
<div id="web_mirror">input: </div>
"""
    }
}
