package dev.smix.fixture

import android.os.Bundle
import android.text.Editable
import android.text.TextWatcher
import android.view.ViewGroup
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.dp
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView

/// A list that reuses its views, and a Compose list with a field low on it.
///
/// Above, a `RecyclerView` of empty fields that all have the id `rc_field`.
/// With `rc_switch` on ("rebind on"), the first row field that takes the
/// focus makes the list put a new row above it at once: the focused view
/// moves down a row and is at the next position of the list. `rc_mirror`
/// shows what each row holds, top to bottom, between bars.
///
/// Below, a `LazyColumn` whose one text field has no name and sits low,
/// where the keyboard covers it, so the list scrolls it above the keyboard
/// when it takes the focus. `lz_mirror` shows what it holds.
class RecyclingActivity : ComponentActivity() {
    private val rows = MutableList(6) { "" }
    private var rebind = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val mirror = TextView(this).apply { id = R.id.rc_mirror }
        fun show() {
            mirror.text = rows.joinToString("|", "|", "|")
        }
        show()
        val list = RecyclerView(this).apply {
            layoutManager = LinearLayoutManager(this@RecyclingActivity)
        }
        list.adapter = Rows(rows, ::show) { adapter ->
            if (rebind) {
                rebind = false
                list.post {
                    rows.add(0, "")
                    adapter.notifyItemInserted(0)
                    show()
                }
            }
        }
        val switch = Button(this).apply {
            id = R.id.rc_switch
            text = "rebind off"
            setOnClickListener {
                rebind = !rebind
                text = if (rebind) "rebind on" else "rebind off"
            }
        }
        val lazy = ComposeView(this).apply { setContent { LowField() } }
        setContentView(
            LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                // pads for the bars and, in a window that resizes, for the keyboard
                fitsSystemWindows = true
                // takes the focus the window gives on entry, so no field has it
                isFocusableInTouchMode = true
                addView(switch)
                addView(mirror)
                val listHeight = resources.displayMetrics.heightPixels * 3 / 10
                addView(list, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, listHeight))
                addView(lazy, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
            },
        )
    }

    private class Holder(val field: EditText) : RecyclerView.ViewHolder(field)

    private class Rows(
        private val rows: MutableList<String>,
        private val changed: () -> Unit,
        private val focused: (RecyclerView.Adapter<*>) -> Unit,
    ) : RecyclerView.Adapter<Holder>() {
        override fun getItemCount() = rows.size

        override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): Holder {
            val field = EditText(parent.context).apply {
                id = R.id.rc_field
                isSingleLine = true
                layoutParams = RecyclerView.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
            }
            val holder = Holder(field)
            field.addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
                override fun afterTextChanged(s: Editable) {
                    val at = holder.bindingAdapterPosition
                    if (at == RecyclerView.NO_POSITION || rows[at] == s.toString()) return
                    rows[at] = s.toString()
                    changed()
                }
            })
            field.setOnFocusChangeListener { _, has -> if (has) focused(this) }
            return holder
        }

        override fun onBindViewHolder(holder: Holder, position: Int) {
            if (holder.field.text.toString() != rows[position]) holder.field.setText(rows[position])
        }
    }
}

@androidx.compose.runtime.Composable
private fun LowField() {
    var value by remember { mutableStateOf("") }
    // the field's top is below the line the keyboard comes up to
    val above = (LocalConfiguration.current.screenHeightDp * 0.45f).dp
    LazyColumn(Modifier.semantics { testTagsAsResourceId = true }) {
        item { Text("lazy: $value", Modifier.testTag("lz_mirror")) }
        item { Spacer(Modifier.height(above)) }
        item { TextField(value = value, onValueChange = { value = it }, modifier = Modifier.fillMaxWidth()) }
        item { Spacer(Modifier.height(24.dp)) }
    }
}
