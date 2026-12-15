// Typing long text in chunks, each read back before the next.
//
// Pure given the `send` it is handed, so every readback sequence a busy
// device produces — a dropped tail, a field that submits itself and
// leaves — can be tested without one.

package dev.smix.runner

object ChunkedInput {
    /// What one chunk of text did to the field it was typed into.
    sealed class ChunkOutcome {
        object Landed : ChunkOutcome()
        data class MissingTail(val rest: String) : ChunkOutcome()

        /// The chunk's end is there and its start is not: `landed`
        /// characters of it arrived, all of them its last ones.
        data class MissingHead(val landed: Int) : ChunkOutcome()
        object Mismatch : ChunkOutcome()

        /// Sent and not judged: the caller said what the field will read,
        /// so the chunk is not held to the text typed.
        object Sent : ChunkOutcome()
    }

    /// One read of the field that was typed into.
    ///
    /// `present` is whether the node is still on screen at all: a field
    /// that submits itself when full can take the screen away with it,
    /// and a node that has gone reads as empty, which is not what it
    /// held. `focused` is whether typing more would still reach it —
    /// `input text` goes wherever focus is, not to a node.
    data class Reading(val text: String, val present: Boolean, val focused: Boolean)

    /// How a chunked `input text` ended.
    ///
    /// `send` deletes `erase` characters before the caret, types `sent`,
    /// and reads the field afterwards; `base` and `chunk` are passed so a
    /// caller can wait for the chunk to land before reading.
    sealed class ChunkedResult {
        data class Done(val held: String, val chunks: Int, val retyped: Int) : ChunkedResult()
        data class Failed(val held: String, val chunk: Int, val of: Int, val retries: Int) : ChunkedResult()

        /// The caller's budget ran out before chunk `chunk` was typed.
        data class OutOfTime(val held: String, val chunk: Int, val of: Int) : ChunkedResult()

        /// The field left the screen after chunk `chunk` was sent. `held`
        /// is its last reading while it was there. `allSent` says whether
        /// that was the last chunk: an app that submits a full field and
        /// moves on has been given everything, and nothing is left to type.
        data class FieldLeft(val held: String, val chunk: Int, val of: Int, val allSent: Boolean) :
            ChunkedResult()

        /// The field no longer has focus after chunk `chunk`, so typing more would
        /// put it in whatever does. `short`: the chunk came up short and that is
        /// how it showed. Not `short`: no chunk is checked (the caller said what
        /// the field will read) and the read after the chunk, with chunks still
        /// to send, found the field without focus.
        data class FocusLeft(val held: String, val chunk: Int, val of: Int, val short: Boolean) : ChunkedResult()
    }

    fun typeInChunks(
        text: String,
        before: String,
        masked: Boolean,
        chunkPoints: Int,
        retypes: Int,
        outOfTime: () -> Boolean,
        judge: (base: String, after: String, chunk: String, masked: Boolean) -> ChunkOutcome = ::chunkOutcome,
        send: (erase: Int, sent: String, base: String, chunk: String) -> Reading,
    ): ChunkedResult {
        val chunks = inputChunks(text, chunkPoints)
        var held = before
        var seen = before
        var retyped = 0
        for ((index, chunk) in chunks.withIndex()) {
            val base = held
            var sent = chunk
            var erase = 0
            var tries = 0
            while (true) {
                // Checked before every `input text`, a retype included: one
                // already sent cannot be taken back, and an answer after the
                // host stopped waiting reaches nobody.
                if (outOfTime()) return ChunkedResult.OutOfTime(seen, index, chunks.size)
                val now = send(erase, sent, base, chunk)
                if (!now.present) {
                    return ChunkedResult.FieldLeft(seen, index, chunks.size, index == chunks.lastIndex)
                }
                seen = now.text
                when (val outcome = judge(base, now.text, chunk, masked)) {
                    ChunkOutcome.Landed -> {
                        held = now.text
                        break
                    }
                    is ChunkOutcome.MissingTail -> {
                        if (!now.focused) return ChunkedResult.FocusLeft(now.text, index, chunks.size, short = true)
                        if (tries == retypes) return ChunkedResult.Failed(now.text, index, chunks.size, tries)
                        tries++
                        retyped++
                        erase = 0
                        sent = outcome.rest
                    }
                    is ChunkOutcome.MissingHead -> {
                        if (!now.focused) return ChunkedResult.FocusLeft(now.text, index, chunks.size, short = true)
                        if (tries == retypes) return ChunkedResult.Failed(now.text, index, chunks.size, tries)
                        tries++
                        retyped++
                        erase = outcome.landed
                        sent = chunk
                    }
                    ChunkOutcome.Mismatch -> return ChunkedResult.Failed(now.text, index, chunks.size, tries)
                    ChunkOutcome.Sent -> {
                        // no short chunk shows that the focus left, so the read says it: the next
                        // chunk would go into whatever holds the focus now
                        if (!now.focused && index != chunks.lastIndex) {
                            return ChunkedResult.FocusLeft(now.text, index, chunks.size, short = false)
                        }
                        held = now.text
                        break
                    }
                }
            }
        }
        return ChunkedResult.Done(held, chunks.size, retyped)
    }

    // with reads no chunk is checked, so keys lost on the way are not typed again: they show as a field that differs
    fun judgeFor(reads: String?): (String, String, String, Boolean) -> ChunkOutcome =
        if (reads == null) ::chunkOutcome else { _, _, _, _ -> ChunkOutcome.Sent }

    /// `text` cut into pieces of at most `size` code points, never
    /// splitting a surrogate pair (a split pair is two characters nobody
    /// typed).
    fun inputChunks(text: String, size: Int): List<String> {
        val out = mutableListOf<String>()
        var start = 0
        while (start < text.length) {
            var end = start
            var points = 0
            while (end < text.length && points < size) {
                end += Character.charCount(text.codePointAt(end))
                points++
            }
            out.add(text.substring(start, end))
            start = end
        }
        return out
    }

    /// Judge one chunk: `base` is what the field held before it, `after`
    /// what it holds now.
    ///
    /// Landed when `after` is `base` with the whole chunk put in once, at
    /// one place (the caret need not be at the end). MissingTail when the
    /// chunk's first characters are there and only its end is not — the
    /// shape a dropped run of key events leaves; typing the rest repairs
    /// it. MissingHead when only its end is there — the shape a keyboard
    /// still binding to the field leaves (measured 2026-09-29 on API 36
    /// with Gboard just started: `cold1-first` arrived as `old1-first`);
    /// the characters that did land sit right before the caret, so
    /// deleting them and typing the chunk again repairs it. Anything else
    /// is Mismatch. A masked field answers only with its length, so it is
    /// judged by length alone and a shortfall is taken as the tail.
    fun chunkOutcome(base: String, after: String, chunk: String, masked: Boolean): ChunkOutcome {
        val grew = after.length - base.length
        if (masked) {
            return when {
                grew == chunk.length -> ChunkOutcome.Landed
                grew in 0 until chunk.length -> ChunkOutcome.MissingTail(chunk.substring(grew))
                else -> ChunkOutcome.Mismatch
            }
        }
        if (grew < 0 || grew > chunk.length) return ChunkOutcome.Mismatch
        for (at in 0..base.length) {
            if (!after.regionMatches(0, base, 0, at)) continue
            if (!after.regionMatches(at + grew, base, at, base.length - at)) continue
            if (!after.regionMatches(at, chunk, 0, grew)) continue
            return if (grew == chunk.length) {
                ChunkOutcome.Landed
            } else {
                ChunkOutcome.MissingTail(chunk.substring(grew))
            }
        }
        for (at in 0..base.length) {
            if (!after.regionMatches(0, base, 0, at)) continue
            if (!after.regionMatches(at + grew, base, at, base.length - at)) continue
            if (!after.regionMatches(at, chunk, chunk.length - grew, grew)) continue
            return ChunkOutcome.MissingHead(grew)
        }
        return ChunkOutcome.Mismatch
    }

    /// Code points per `input text` call.
    ///
    /// Measured on the fixture's field, 2026-09-26, ten tries per length
    /// with our own `yes` processes adding load: at load 11–15 and again
    /// at 19–28, 8 / 16 / 32 / 64 characters landed whole 10 of 10, and
    /// 120 landed whole 2 and 7 of 10 (the rest arrived as 101, 68 and 97
    /// characters). Half the longest length that held both times.
    const val INPUT_CHUNK_POINTS: Int = 32

    /// Times one chunk's missing tail is typed again before giving up.
    const val INPUT_CHUNK_RETYPES: Int = 3

    /// What holds the input focus now, said only when it is not the
    /// field's own app — empty otherwise. An input method's own screen (a
    /// stylus introduction) or a system dialog that comes up while a field
    /// is typed into takes the keys that follow, and the field's read-back
    /// shows only that characters went missing.
    fun focusNow(fieldPackage: String?, focusedPackage: String?): String {
        if (focusedPackage == null || focusedPackage == fieldPackage) return ""
        return " The window holding the input focus now belongs to $focusedPackage" +
            (fieldPackage?.let { ", not to $it" } ?: "") +
            ": something came up in front of the field while it was typed into, " +
            "and keys sent since went to it."
    }

    /// Why typing stopped part-way, for a field that went away or lost
    /// focus while text was still to be typed. Nothing more was sent in
    /// either case: `input text` goes where focus is, not to a node.
    /// With a masking field or a declared secret it gives lengths only.
    /// A focus that left says whether a short chunk showed it.
    fun stoppedMessage(result: ChunkedResult, text: String, whichField: String, masked: Boolean, secret: Boolean): String {
        val (held, chunk, of) = when (result) {
            is ChunkedResult.FieldLeft -> Triple(result.held, result.chunk, result.of)
            is ChunkedResult.FocusLeft -> Triple(result.held, result.chunk, result.of)
            else -> error("stoppedMessage is for a field that left or lost focus, not $result")
        }
        val why = when {
            result is ChunkedResult.FieldLeft -> "left the screen after chunk ${chunk + 1} of $of was sent"
            (result as ChunkedResult.FocusLeft).short -> "lost focus with chunk ${chunk + 1} of $of short"
            else -> "no longer had focus when it was read after chunk ${chunk + 1} of $of was sent"
        }
        val unchecked = if (result is ChunkedResult.FocusLeft && !result.short) {
            " With reads no chunk is checked, so this does not say whether that chunk arrived whole."
        } else {
            ""
        }
        val (typing, had) = if (masked || secret) {
            "${text.length} character(s)" to "${held.length} character(s)"
        } else {
            "\"$text\"" to "\"$held\""
        }
        return "input-text: $whichField $why, typing $typing; it held $had when last read.$unchecked " +
            "Nothing more was typed: the rest would have gone into whatever holds focus now, which is not this field."
    }

    /// No editable field had focus once the wait of [boundMs] was over.
    fun noFocusedFieldMessage(boundMs: Long): String =
        "input-text: no editable field had focus after ${boundMs}ms. `input text` types into the focused " +
            "field and there was none, so the characters would have gone nowhere while this reported success."

    /// Why a chunk did not land: which chunk, how many times its tail was
    /// typed again, and what the field held. With a masking field or a
    /// declared secret it gives lengths only.
    fun chunkMessage(
        text: String,
        whichField: String,
        masked: Boolean,
        secret: Boolean,
        before: String,
        now: String,
        index: Int,
        of: Int,
        retries: Int,
        keyboard: () -> String?,
    ): String = if (masked || secret) {
        "input-text: chunk ${index + 1} of $of did not land in " + (if (masked) "the masked field " else "the field ") +
            "$whichField after $retries retype(s) of its missing tail: it went " +
            "from ${before.length} to ${now.length} characters for ${text.length} " +
            "typed. " + (
                if (masked) {
                    "A masked node reports its length and never its characters, " +
                        "so the length is the only evidence there is, and it does not add up."
                } else {
                    "The text was declared a secret, so only lengths are said, and they do not add up."
                }
                )
    } else {
        "input-text: typed \"$text\" into $whichField in $of chunk(s); chunk " +
            "${index + 1} did not land after $retries retype(s) of its missing " +
            "tail. The field held \"$before\" and holds \"$now\". " +
            (
                TextEntry.composedByKeyboard(before, now, text)?.let {
                    TextEntry.composedSentence(it, keyboard()).trimStart()
                } ?: (
                    "Characters are missing from the middle, or there are characters " +
                        "this step did not type — neither is repaired by typing more."
                    )
                )
    }
}
