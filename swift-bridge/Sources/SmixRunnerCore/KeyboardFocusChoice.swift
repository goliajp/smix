// Which element hideKeyboard takes for the one the keyboard types into.
public enum KeyboardFocusChoice {
  /// - Parameters:
  ///   - byPredicate: what the public query `hasKeyboardFocus == true` found.
  ///   - textViewsHoldingFocus: text views read as holding the focus by any
  ///     other way. They decide nothing: only the query's answer counts.
  public static func pick<Element>(
    byPredicate: Element?, textViewsHoldingFocus: [Element]
  ) -> Element? {
    byPredicate
  }
}
