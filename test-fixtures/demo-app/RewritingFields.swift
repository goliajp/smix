import UIKit

/// Two fields that do not keep what was typed the way it was typed, for
/// reading what `fill` says about a field that rewrites its input, and one
/// ordinary field without an identifier.
///
/// `rw-upper` turns its text into capitals on every change, at once.
/// `rw-delayed` applies each change `d` ms late, `d` from
/// `-rewriting-delay-ms <d>` (0 applies it at once). It starts holding
/// `zq-held`, which is not the start of anything a check types, or nothing
/// with `-rewriting-empty`. `rw-delay` names the delay in force.
/// The field labelled `unnamed field` starts holding `zq-anon`.
final class RewritingFieldsController: UIViewController, UITextFieldDelegate {
  private let upper = UITextField()
  private let delayed = UITextField()
  private let unnamed = UITextField()
  private let delayMs = RewritingFieldsController.argument("-rewriting-delay-ms").flatMap(Int.init) ?? 0

  static func argument(_ name: String) -> String? {
    let args = CommandLine.arguments
    guard let i = args.firstIndex(of: name), i + 1 < args.count else { return nil }
    return args[i + 1]
  }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    let label = UILabel()
    label.text = "delay \(delayMs) ms"
    label.accessibilityIdentifier = "rw-delay"

    field(upper, id: "rw-upper", placeholder: "capitals")
    upper.addAction(UIAction { [weak self] _ in self?.capitalise() }, for: .editingChanged)
    field(delayed, id: "rw-delayed", placeholder: "late")
    delayed.text = CommandLine.arguments.contains("-rewriting-empty") ? "" : "zq-held"
    delayed.delegate = self
    field(unnamed, placeholder: "unnamed")
    unnamed.accessibilityLabel = "unnamed field"
    unnamed.text = "zq-anon"

    let column = UIStackView(arrangedSubviews: [label, upper, delayed, unnamed])
    column.axis = .vertical
    column.spacing = 16
    column.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(column)
    NSLayoutConstraint.activate([
      column.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 20),
      column.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 20),
      column.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -20),
    ])
  }

  private func field(_ f: UITextField, id: String? = nil, placeholder: String) {
    f.accessibilityIdentifier = id
    f.placeholder = placeholder
    f.borderStyle = .roundedRect
    f.autocorrectionType = .no
    f.autocapitalizationType = .none
    f.spellCheckingType = .no
  }

  private func capitalise() {
    let text = upper.text ?? ""
    if text != text.uppercased() { upper.text = text.uppercased() }
  }

  func textField(
    _ textField: UITextField, shouldChangeCharactersIn range: NSRange, replacementString string: String
  ) -> Bool {
    guard delayMs > 0 else { return true }
    DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(delayMs)) {
      let now = (textField.text ?? "") as NSString
      // a change queued against text that has since grown or shrunk lands where it still fits
      let from = min(range.location, now.length)
      let at = NSRange(location: from, length: min(range.length, now.length - from))
      textField.text = now.replacingCharacters(in: at, with: string)
    }
    return false
  }
}
