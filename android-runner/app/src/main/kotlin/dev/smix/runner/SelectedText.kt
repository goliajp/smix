// What a clear by keys rests on: which fields are cleared that way, and
// what the field's node says of its text and its selection between the keys.

package dev.smix.runner

object SelectedText {
    /** The text a field holds and the ends of its selection, from one read of its node. */
    data class Shown(val held: String, val start: Int, val end: Int) {
        /** All the text is selected; a field that holds nothing has no whole selection. */
        val whole: Boolean get() = held.isNotEmpty() && minOf(start, end) == 0 && maxOf(start, end) == held.length
    }

    /** The hint an empty field shows is not text it holds, so its length does not count. */
    fun of(text: CharSequence?, showingHint: Boolean, start: Int, end: Int): Shown =
        Shown(FieldText.held(text, showingHint), start, end)

    /**
     * Whether a field is cleared by keys: any but a Compose one, told by
     * the key every Compose node lists. Setting a Compose field's text
     * restarts no input session, so it loses no key to begin with. A list
     * that could not be read (null) says nothing of the field: not by keys.
     * Nor one the caller asked to have [setFirst].
     */
    fun byKeys(setFirst: Boolean, extraData: List<String>?): Boolean =
        !setFirst && extraData != null && FieldNote.COMPOSE_EXTRA !in extraData

    /** Delete changed nothing: the same text, still wholly selected. */
    fun untouched(before: Shown?, after: Shown?): Boolean =
        before != null && after != null && before.held == after.held && after.whole
}
