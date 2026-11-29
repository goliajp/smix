package dev.smix.runner

import android.app.Instrumentation
import android.app.UiAutomation

/// The runner's one UiAutomation connection.
///
/// By default a UiAutomation connection suppresses every other
/// accessibility service while it lives, so with the runner up TalkBack
/// and Switch Access could not run, and an app under test never read its
/// screen reader as on. Every caller asks with the same flag: asking with
/// another one drops the connection and makes a new one with that flag.
val Instrumentation.automation: UiAutomation
    get() = getUiAutomation(UiAutomation.FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES)
