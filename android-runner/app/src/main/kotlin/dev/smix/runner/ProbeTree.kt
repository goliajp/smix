package dev.smix.runner

/// What a probe said when it was asked for its tree: the roots, or why it
/// has none. Both are null when it gave neither.
class ProbeTree private constructor(val roots: String?, val refused: String?) {
    companion object {
        /// `error` is the probe's own text and is kept as it is, except
        /// after [COULD_NOT_READ], where the probe writes the exception as
        /// the app's code prints it. That can quote what is on the screen,
        /// so only the exception's class is kept.
        fun of(roots: String?, error: String?): ProbeTree = ProbeTree(roots, error?.let(::ownWords))

        private fun ownWords(error: String): String {
            if (!error.startsWith(COULD_NOT_READ)) return error
            val named = error.removePrefix(COULD_NOT_READ).removePrefix(": ").substringBefore(": ")
            return if (EXCEPTION_CLASS.matches(named)) "$COULD_NOT_READ: $named" else COULD_NOT_READ
        }

        private const val COULD_NOT_READ = "the probe could not read the tree"

        /// A class with its package, named as exceptions are. `toString` can
        /// be overridden to return any text, and a looser shape would let
        /// `jane.Doe` through.
        private val EXCEPTION_CLASS =
            Regex("""([a-z_][a-zA-Z0-9_]*\.)+([A-Z][a-zA-Z0-9_]*\$)*[A-Z][a-zA-Z0-9_]*(Exception|Error)""")
    }
}
