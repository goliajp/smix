import Foundation

/// A fill or a clear that names a field: is it looked for, and what
/// happens when it is not there?
///
/// The runner used to look for a typable element with the named text
/// once, and when none matched it focused the first typable element on
/// screen and typed there. A caller who named one field had the text go
/// into another, and was told it succeeded. A named field that is not
/// on screen is now not found, and nothing is focused or typed.
///
/// Typing where focus already is stays what it was, and stays separate:
/// only the form that names no field (`_focused_`, or no text at all)
/// looks for nothing. The key-events mode used to look for nothing too,
/// and typed a named field's text into whatever held focus. Whether there is anything focused to type
/// into is `FillFocusPolicy`'s question, not this one's.
public enum FillTargetPolicy {
  /// Where the look for the named field found it.
  public enum Found: Equatable, Sendable {
    /// A typable element in the app's tree.
    case inApp
    /// Behind a native modal, among the windows the caller asked to see
    /// through (`include=all-windows`).
    case behindAModal
    /// Nowhere the caller asked to look.
    case nowhere
  }

  public enum Decision: Equatable, Sendable {
    /// The named field was found and focused: type into it.
    case type
    /// The named field is not on screen: answer not found, type nothing.
    case notFound
  }

  /// Whether `selectorText` names a field. The empty text and `_focused_`
  /// name none: they type where focus already is.
  public static func namesAField(_ selectorText: String) -> Bool {
    !selectorText.isEmpty && selectorText != "_focused_"
  }

  /// Whether a fill looks for the field it names before typing. The
  /// dispatch mode is not asked: it changes how the characters are sent,
  /// never where, so a named field is looked for in every mode.
  public static func looksForTheField(selectorText: String) -> Bool {
    namesAField(selectorText)
  }

  /// What a fill or a clear that looked for its field does with what the
  /// look found. There is no other field to fall back on.
  public static func decide(_ found: Found) -> Decision {
    switch found {
    case .inApp, .behindAModal: return .type
    case .nowhere: return .notFound
    }
  }
}
