// SelectorResolver injection boundary, plus LabelResolver for
// Locator.toHaveCount / toHaveLabel.
//
// FillResolver answers App.fill alone.
//
// App takes a SelectorResolver in its constructor; default impl wraps
// the UniFFI Kotlin binding `uniffi.smix.resolveSelector`. JVM unit
// tests pass an in-memory mock so they don't trigger JNA initialization
// (which can't load `libuniffi_smix.so` on host macOS — that .so is
// Android-only).

package dev.smix.sdk

/**
 * Functional interface wrapping the Rust selector resolver (single-id
 * or all-id list).
 */
fun interface SelectorResolver {
    fun resolve(treeJson: String, selectorJson: String): List<String>
}

/**
 * Functional interface wrapping `resolve_selector_labels` — returns
 * each matched node's `.label` (empty string when label is None).
 * Used by Locator.toHaveCount / toHaveLabel.
 */
fun interface LabelResolver {
    fun resolve(treeJson: String, selectorJson: String): List<String>
}

/**
 * Functional interface wrapping `screen_unread`: what a tree did not read
 * of the app, null when it read it. Used by Locator.toHaveCount(0), whose
 * zero says nothing on a tree without the app.
 */
fun interface ScreenReading {
    fun unread(treeJson: String): String?
}

/**
 * Functional interface wrapping `fill_identifier`: the identifier a fill
 * taps and fills by, empty when the first match has none, null when nothing
 * matches. It throws when that identifier could send the text to another
 * field.
 */
fun interface FillResolver {
    fun resolve(treeJson: String, selectorJson: String, secret: Boolean): String?
}

/**
 * Default resolver — UniFFI-backed. Lazy lambda capture defers
 * `uniffi.smix` class load to .resolve() invocation (JNA-safe).
 */
internal val DefaultFfiResolver: SelectorResolver =
    SelectorResolver { treeJson, selectorJson ->
        uniffi.smix.resolveSelector(treeJson, selectorJson)
    }

/** Default fill resolver — UniFFI-backed via `uniffi.smix.fillIdentifier`. */
internal val DefaultFfiFillResolver: FillResolver =
    FillResolver { treeJson, selectorJson, secret ->
        uniffi.smix.fillIdentifier(treeJson, selectorJson, secret)
    }

/**
 * The library's fill resolver beside the library's resolver. A caller's own
 * [resolver] answers for a screen the library does not know, so none is
 * given beside it.
 */
internal fun fillResolverBeside(resolver: SelectorResolver): FillResolver? =
    if (resolver === DefaultFfiResolver) DefaultFfiFillResolver else null

/**
 * Default labels resolver — UniFFI-backed via
 * `uniffi.smix.resolveSelectorLabels`.
 */
internal val DefaultFfiLabelsResolver: LabelResolver =
    LabelResolver { treeJson, selectorJson ->
        uniffi.smix.resolveSelectorLabels(treeJson, selectorJson)
    }

/** Default screen reading — UniFFI-backed via `uniffi.smix.screenUnread`. */
internal val DefaultFfiScreenReading: ScreenReading =
    ScreenReading { treeJson -> uniffi.smix.screenUnread(treeJson) }
