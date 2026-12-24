package dev.smix.fixture

import android.app.Activity
import android.os.Bundle
import android.content.Intent
import android.content.pm.PackageManager
import android.provider.Settings
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView

/// The Android counterpart of `test-fixtures/demo-app`: an ordinary
/// app, built by hand rather than scaffolded so there is nothing in it
/// but the three views the gates address.
///
/// The result label stays empty until Submit is pressed, so asserting
/// on it distinguishes what the app received from what smix believes it
/// typed — a read of the field's own value would be measuring the same
/// path under test.
class MainActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        handOverIfAsked()

        val input = EditText(this).apply {
            id = R.id.fixture_input
            hint = "type here"
        }
        val result = TextView(this).apply {
            id = R.id.fixture_result
            text = "nothing submitted"
        }
        // what Submit received, counted where nothing reads the result label
        var submits = 0
        logSubmits(submits)
        val submitCount = TextView(this).apply {
            id = R.id.fixture_submit_count
            text = "submits 0"
        }
        val submit = Button(this).apply {
            id = R.id.fixture_submit
            text = "Submit"
            setOnClickListener {
                result.text = input.text.toString()
                submits += 1
                submitCount.text = "submits $submits"
                logSubmits(submits)
            }
        }

        // A field named by the layout around it, with nothing on the
        // field itself. A consumer's hand-written Kotlin views are all
        // this shape: the contentDescription sits on the wrapper, so a
        // selector resolves to the wrapper and the tap lands at its
        // centre — which is not inside the input, because the wrapper
        // is taller. 6.7.1 required the focused field to contain the
        // tap point and refused every fill in that app.
        val wrappedInput = EditText(this).apply { hint = "wrapped" }
        val wrapper = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            contentDescription = "wrapped-field"
            // The field sits at the top and a tall block of help text
            // below it, so the wrapper's centre lands on the text and
            // not on the field. That is the geometry that matters: a
            // wrapper whose centre happens to fall inside its input
            // would pass whatever the rule is.
            addView(wrappedInput)
            addView(
                TextView(this@MainActivity).apply {
                    text = (1..8).joinToString("\n") { "help line $it" }
                },
            )
        }

        // A way into the Compose screen that a FLOW can take.
        //
        // The behaviour gate reaches it with `am start -n .ComposeActivity`,
        // which is a shell command; a yaml flow has no such verb, and the
        // corpus flow for the dialog needs to get there the way a person
        // would. `launchApp` starts the launcher activity, which is this
        // one — so without a control here, no flow can reach Compose at all.
        val toCompose = Button(this).apply {
            text = "Compose screen"
            contentDescription = "open-compose"
            id = View.generateViewId()
            setOnClickListener {
                startActivity(Intent(this@MainActivity, ComposeActivity::class.java))
            }
        }

        // The way into the scrolling screen, for the same reason as the
        // Compose button above: a flow has no verb that starts an
        // activity, so without a control here no flow can reach it.
        val toScroll = Button(this).apply {
            text = "Scroll screen"
            contentDescription = "open-scroll"
            id = View.generateViewId()
            setOnClickListener {
                startActivity(Intent(this@MainActivity, ScrollActivity::class.java))
            }
        }

        // The way into the screen back cannot leave. Same reason as the
        // two buttons above: a flow has no verb that starts an activity.
        val toBlocked = Button(this).apply {
            text = "Blocked screen"
            contentDescription = "open-blocked"
            id = View.generateViewId()
            setOnClickListener {
                startActivity(Intent(this@MainActivity, BlockedActivity::class.java))
            }
        }

        // The way into the screen that carries a hosted View. Same
        // reason as the three buttons above: a flow has no verb that
        // starts an activity.
        val toInterop = Button(this).apply {
            text = "Interop screen"
            contentDescription = "open-interop"
            id = View.generateViewId()
            setOnClickListener {
                startActivity(Intent(this@MainActivity, InteropActivity::class.java))
            }
        }

        // The reset form with a code field that submits itself. Same
        // reason as the buttons above: a flow has no verb that starts
        // an activity.
        val toCode = Button(this).apply {
            text = "Code screen"
            contentDescription = "open-code"
            id = R.id.fixture_open_code
            setOnClickListener {
                startActivity(Intent(this@MainActivity, CodeActivity::class.java))
            }
        }

        // A window belonging to somebody else, over this app, on
        // demand.
        //
        // The judgement it exists for is "smix reports what is above
        // the app": a consumer's keyboard opened its own dialog over a
        // field, and nothing said so. The obvious subject — `am crash`,
        // whose dialog belongs to package `android` — is refused by the
        // system after repeated crashes and lands on the launcher
        // instead, so a gate built on it is red for the wrong reason
        // about a third of the time (measured, emulator-5554).
        //
        // The permission dialog is owned by the permission controller,
        // takes focus, carries buttons, and comes up every time the
        // permission is not held.
        val askCamera = Button(this).apply {
            text = "Ask for the camera"
            contentDescription = "ask-camera"
            id = R.id.fixture_ask_camera
            setOnClickListener {
                requestPermissions(arrayOf(android.Manifest.permission.CAMERA), 1)
            }
        }

        // The system share sheet, over this app. It belongs to the
        // system's intent resolver, not to the app, and under gesture
        // navigation there is no back button on screen to tap — a
        // consumer looking for one found none (feedback #8). What
        // closes it is the back key, and that is what this is for.
        val share = Button(this).apply {
            text = "Share"
            contentDescription = "open-share"
            id = View.generateViewId()
            setOnClickListener {
                val send = Intent(Intent.ACTION_SEND)
                    .setType("text/plain")
                    .putExtra(Intent.EXTRA_TEXT, "smix fixture")
                startActivity(Intent.createChooser(send, null))
            }
        }

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(TextView(this@MainActivity).apply { text = "smix fixture" })
            givenWords()?.let { addView(it) }
            addView(input)
            addView(wrapper)
            addView(submit)
            addView(result)
            addView(toCompose)
            addView(toScroll)
            addView(toBlocked)
            addView(toInterop)
            // One row, so nothing above moves and the new button is not
            // pushed below a screen this layout cannot scroll.
            addView(
                LinearLayout(this@MainActivity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    addView(askCamera)
                    addView(share)
                    addView(toCode)
                },
            )
            // Last, in one row, so nothing above moves.
            addView(lastRow(submitCount))
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }
        setContentView(root)
    }

    // the string extras named `word.…` this start was given, as they came;
    // a start without any has no such view, so its screen is the usual one
    private fun givenWords(): TextView? {
        val names = intent.extras?.keySet().orEmpty().filter { it.startsWith(WORD) }.sorted()
        if (names.isEmpty()) return null
        return TextView(this).apply {
            id = R.id.fixture_given_words
            text = names.joinToString(" | ") { "${it.removePrefix(WORD)}=${intent.getStringExtra(it)}" }
        }
    }

    private fun lastRow(submitCount: TextView) = LinearLayout(this).apply {
        orientation = LinearLayout.HORIZONTAL
        addView(submitCount)
        addView(entry(R.id.fixture_ask_camera_again, "ask again") {
            requestPermissions(arrayOf(android.Manifest.permission.CAMERA), ASK_AGAIN)
        })
        addView(entry(R.id.fixture_hand_over_next_launch, "hand over") {
            getSharedPreferences(PREFS, MODE_PRIVATE).edit().putBoolean(HAND_OVER, true).apply()
        })
        addView(entry(R.id.fixture_start_sticky, "sticky") {
            startService(Intent(this@MainActivity, StickyService::class.java))
        })
        addView(entry(R.id.fixture_open_rewriting, "rewriting") {
            startActivity(Intent(this@MainActivity, RewritingActivity::class.java))
        })
    }

    private fun entry(id: Int, words: String, action: () -> Unit) = Button(this).apply {
        this.id = id
        text = words
        setOnClickListener { action() }
    }

    // `fixture_hand_over_next_launch` leaves a mark; the next cold start of
    // the app opens the system settings at once and clears it, so a launch
    // whose window is not the app's is there to be read
    private fun handOverIfAsked() {
        if (startedInThisProcess) return
        startedInThisProcess = true
        val prefs = getSharedPreferences(PREFS, MODE_PRIVATE)
        if (!prefs.getBoolean(HAND_OVER, false)) return
        prefs.edit().putBoolean(HAND_OVER, false).commit()
        startActivity(Intent(Settings.ACTION_SETTINGS))
    }

    // `fixture_ask_camera_again` asks once more, once, right after a refusal
    override fun onRequestPermissionsResult(code: Int, permissions: Array<String>, results: IntArray) {
        super.onRequestPermissionsResult(code, permissions, results)
        if (code == ASK_AGAIN && results.firstOrNull() == PackageManager.PERMISSION_DENIED) {
            requestPermissions(arrayOf(android.Manifest.permission.CAMERA), ASKED_AGAIN)
        }
    }

    private companion object {
        const val ASK_AGAIN = 2
        const val ASKED_AGAIN = 3
        const val PREFS = "fixture"
        const val WORD = "word."
        const val HAND_OVER = "hand_over_next_launch"
        var startedInThisProcess = false
    }

    // The ids come from res/values/ids.xml so `viewIdResourceName` —
    // what smix reads as an element's identifier — carries a name
    // rather than a generated number.
}
