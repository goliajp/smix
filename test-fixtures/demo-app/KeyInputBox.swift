import UIKit

/// A view that takes keys without being a text field: it adopts
/// `UIKeyInput`, and no accessibility element stands for it.
final class KeyInputBox: UIView, UIKeyInput {
  private(set) var text = ""
  private(set) var inserts = 0
  private(set) var deletes = 0
  var onChange: (() -> Void)?

  var autocorrectionType: UITextAutocorrectionType = .no
  var autocapitalizationType: UITextAutocapitalizationType = .none
  var spellCheckingType: UITextSpellCheckingType = .no

  override var canBecomeFirstResponder: Bool { true }
  var hasText: Bool { !text.isEmpty }

  func insertText(_ added: String) {
    inserts += 1
    text += added
    onChange?()
  }

  func deleteBackward() {
    deletes += 1
    text = String(text.dropLast())
    onChange?()
  }

  func hold(_ start: String) {
    text = start
    inserts = 0
    deletes = 0
    onChange?()
  }
}
