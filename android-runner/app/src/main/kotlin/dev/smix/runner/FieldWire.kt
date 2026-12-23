package dev.smix.runner

internal object FieldWire {
    /// Resource-id spellings to try for a short id, most likely first.
    /// Compose with `testTagsAsResourceId = true` emits the bare string on
    /// some layouts (FlowRow) and `<pkg>:id/<short>` on others (older
    /// LazyRow); the package comes from the `App-Bundle-Id` header. The
    /// runner's own test package stays for the self-tests' fixtures.
    fun viewIdCandidates(shortId: String, targetPackage: String?): List<String> = buildList {
        add(shortId)
        if (!targetPackage.isNullOrBlank()) {
            add("$targetPackage:id/$shortId")
        }
        add("dev.smix.runner.test:id/$shortId")
    }

    /// Both spellings of a short id, the bare one and `<any package>:id/<short>`,
    /// as one pattern over the whole resource name.
    fun viewIdPattern(shortId: String): java.util.regex.Pattern =
        Regex("(?:.*:id/)?${Regex.escape(shortId)}").toPattern()

    /// Which spelling found the node: `matched` is the candidate the
    /// framework lookup hit, null when the walk took over. The strict
    /// lookup and the walk return the same node, so without this a
    /// spelling that never matches goes unnoticed.
    fun viewIdMatchKind(matched: String?, shortId: String, targetPackage: String?): String =
        when {
            matched == null -> "walk"
            matched == shortId -> "bare"
            !targetPackage.isNullOrBlank() && matched == "$targetPackage:id/$shortId" -> "qualified"
            matched == "dev.smix.runner.test:id/$shortId" -> "runner-test"
            else -> "other-package"
        }

    /// Did the characters reach the field?
    ///
    /// A plain field can be asked directly: its accessibility node
    /// carries what it holds, so the honest evidence is that the node now
    /// holds what it held before with what was typed put in once.
    ///
    /// A masked field cannot answer that question at all. Its node
    /// reports one bullet per character and never the characters, so
    /// `contains` is false for every fill that ever worked — the
    /// verdict 6.4.0 shipped, and the one that stopped a consumer's
    /// twenty-flow suite at the flow that signs in. What a mask can
    /// still tell you is how much longer it got, so that is what is
    /// asked of it.
    ///
    /// `isPassword` comes from the node saying so
    /// (`AccessibilityNodeInfo.isPassword`), never from the text
    /// looking like a mask. A field holding `aaaa` is not masked, and a
    /// predicate that guessed would quietly stop checking content for
    /// anyone whose password repeats a character.
    fun textLanded(
        before: String,
        after: String,
        dispatched: String,
        isPassword: Boolean,
    ): Boolean =
        if (isPassword) {
            after.length - before.length == dispatched.length
        } else {
            // What was there, with what was typed put in once, at one
            // place — the caret need not be at the end. It was
            // `after.contains(dispatched)`, which also holds for a field
            // with characters beside the typed ones: `mocmock@…`
            // passed as `mock@…` landing (2026-09-25, under load).
            (0..before.length).any { at ->
                after.length == before.length + dispatched.length &&
                    after.regionMatches(0, before, 0, at) &&
                    after.regionMatches(at, dispatched, 0, dispatched.length) &&
                    after.regionMatches(at + dispatched.length, before, at, before.length - at)
            }
        }
}
