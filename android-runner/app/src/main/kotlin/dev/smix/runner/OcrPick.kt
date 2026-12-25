package dev.smix.runner

/** Which recognized lines are the text asked for. */
object OcrPick {
    /**
     * The indices in [lines] that are [needle], letter case aside: the lines
     * that read exactly it, else every line that contains it. An exact line
     * wins because "Allow" is also inside "Don't Allow"; several are all
     * given, because choosing one of them is not this side's to do.
     */
    fun matches(needle: String, lines: List<String>): List<Int> {
        val asked = needle.trim().lowercase()
        if (asked.isEmpty()) return emptyList()
        val read = lines.map { it.trim().lowercase() }
        val exact = read.indices.filter { read[it] == asked }
        return exact.ifEmpty { read.indices.filter { asked in read[it] } }
    }
}
