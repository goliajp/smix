import UIKit

/// One multi-line text view, `long_area`, about five lines tall, whose text
/// runs past its centre. A tap at the centre puts the caret among the words,
/// not after the last one, so a clear that only sends delete keys from the
/// caret leaves the words after it. It starts holding `area-old-zq` and
/// words after it, which is not the start of anything a check types.
/// A drag from inside it into the keyboard takes the keyboard down, though
/// the text fits; nothing else on the screen does.
final class LongAreaController: UIViewController {
  private let area = UITextView()

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    area.accessibilityIdentifier = "long_area"
    area.font = .systemFont(ofSize: 17)
    area.autocorrectionType = .no
    area.autocapitalizationType = .none
    area.spellCheckingType = .no
    area.keyboardDismissMode = .interactive
    area.alwaysBounceVertical = true
    area.layer.borderWidth = 1
    area.layer.borderColor = UIColor.separator.cgColor
    area.text = "area-old-zq and several words after it, line after line, that reach well past the middle of"
      + " this area so that a tap at its centre lands among them"
    area.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(area)
    NSLayoutConstraint.activate([
      area.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 20),
      area.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 20),
      // a fixed width, so the text takes the same lines on a wider screen
      area.widthAnchor.constraint(equalToConstant: 320),
      // five lines of the 17-point font and the view's own top and bottom insets
      area.heightAnchor.constraint(equalToConstant: 5 * 21 + 16),
    ])
  }
}
