import UIKit

/// Two text fields that share the identifier `twin_field`, told apart by
/// their place alone. The second refuses the focus, so a tap on it leaves
/// the focus where it was. `twin_low` moves the pair below the line the
/// keyboard comes up to, where the scroll view moves the focused one above
/// it. `twin_mirror_a` and `twin_mirror_b` show what each holds.
final class TwinFieldsController: UIViewController, UITextFieldDelegate {
  private let scroll = AboveKeyboardScrollView()
  private let spacer = UIView()
  private let first = UITextField()
  private let second = UITextField()
  private let mirrors = [UILabel(), UILabel()]
  private var high: NSLayoutConstraint?
  private var low: NSLayoutConstraint?

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    mirrors[0].accessibilityIdentifier = "twin_mirror_a"
    mirrors[1].accessibilityIdentifier = "twin_mirror_b"
    for (f, start) in [(first, "twin-a-zq"), (second, "twin-b-zq")] {
      f.accessibilityIdentifier = "twin_field"
      f.text = start
      f.delegate = self
      f.borderStyle = .roundedRect
      f.autocorrectionType = .no
      f.autocapitalizationType = .none
      f.spellCheckingType = .no
      f.heightAnchor.constraint(equalToConstant: 36).isActive = true
      f.addAction(UIAction { [weak self] _ in self?.show() }, for: .editingChanged)
    }
    show()
    let toLow = UIButton(type: .system, primaryAction: UIAction(title: "low") { [weak self] _ in self?.moveLow() })
    toLow.accessibilityIdentifier = "twin_low"

    let top = UIStackView(arrangedSubviews: mirrors + [toLow])
    let column = UIStackView(arrangedSubviews: [spacer, first, second])
    for stack in [top, column] {
      stack.axis = .vertical
      stack.spacing = 12
    }
    for v in [top, scroll, column] { v.translatesAutoresizingMaskIntoConstraints = false }
    view.addSubview(top)
    view.addSubview(scroll)
    scroll.addSubview(column)
    high = spacer.heightAnchor.constraint(equalToConstant: 0)
    low = spacer.heightAnchor.constraint(equalTo: view.heightAnchor, multiplier: 0.6)
    high?.isActive = true
    NSLayoutConstraint.activate([
      top.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 8),
      top.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 20),
      top.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -20),
      scroll.topAnchor.constraint(equalTo: top.bottomAnchor, constant: 8),
      scroll.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      scroll.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      scroll.bottomAnchor.constraint(equalTo: view.bottomAnchor),
      column.topAnchor.constraint(equalTo: scroll.contentLayoutGuide.topAnchor),
      column.bottomAnchor.constraint(equalTo: scroll.contentLayoutGuide.bottomAnchor),
      column.leadingAnchor.constraint(equalTo: scroll.frameLayoutGuide.leadingAnchor, constant: 20),
      column.trailingAnchor.constraint(equalTo: scroll.frameLayoutGuide.trailingAnchor, constant: -20),
    ])
  }

  func textFieldShouldBeginEditing(_ textField: UITextField) -> Bool { textField !== second }

  private func moveLow() {
    high?.isActive = false
    low?.isActive = true
  }

  private func show() {
    mirrors[0].text = first.text
    mirrors[1].text = second.text
  }
}
