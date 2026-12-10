import UIKit

/// The app's own word on whether a software keyboard shows, set from
/// UIKit's keyboardDidShow and keyboardDidHide: "keyboard shown" or
/// "keyboard hidden". A screen puts one under an identifier of its own, so
/// a check of a keyboard put away reads the result from the app rather
/// than from the tree the command itself read.
final class KeyboardWitness: UILabel {
  init(identifier: String) {
    super.init(frame: .zero)
    accessibilityIdentifier = identifier
    text = "keyboard hidden"
    let center = NotificationCenter.default
    center.addObserver(forName: UIResponder.keyboardDidShowNotification, object: nil, queue: .main) { [weak self] note in
      let frame = (note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect) ?? .zero
      // a hardware keyboard leaves only the shortcut bar: the frame is short
      self?.text = frame.height > 150 ? "keyboard shown" : "keyboard hidden"
    }
    center.addObserver(forName: UIResponder.keyboardDidHideNotification, object: nil, queue: .main) { [weak self] _ in
      self?.text = "keyboard hidden"
    }
  }

  required init?(coder: NSCoder) { fatalError("not built from a nib") }
}
