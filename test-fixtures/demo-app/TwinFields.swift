import UIKit

/// Two text fields that share the identifier `twin_field`, told apart by
/// their place alone. The second refuses the focus, so a tap on it leaves
/// the focus where it was. `twin_low` moves the pair below the line the
/// keyboard comes up to, where the scroll view moves the focused one above
/// it. `twin_mirror_a` and `twin_mirror_b` show what each holds.
///
/// Below them two groups. Each is a frame that takes no text, the frame's
/// input, which has no name and is beside the frame in the tree, and a second
/// input with the frame's identifier, clear of the frame. The input of
/// `twin_bare` ("bare row") is not under the frame's centre, so a tap there
/// leaves the focus where it was; that of `twin_frame` ("framed row") is.
/// `twin_mirror_bare_own`, `twin_mirror_bare_other`, `twin_mirror_frame_own`
/// and `twin_mirror_frame_other` show what the four hold.
final class TwinFieldsController: UIViewController, UITextFieldDelegate {
  private let scroll = AboveKeyboardScrollView()
  private let spacer = UIView()
  private let first = UITextField()
  private let second = UITextField()
  private let mirrors = [UILabel(), UILabel()]
  private let groups = [
    FrameGroup("twin_bare", "bare row", mirrors: "twin_mirror_bare", shareOfWidth: 0.3),
    FrameGroup("twin_frame", "framed row", mirrors: "twin_mirror_frame", shareOfWidth: 0.9),
  ]
  private var high: NSLayoutConstraint?
  private var low: NSLayoutConstraint?

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    mirrors[0].accessibilityIdentifier = "twin_mirror_a"
    mirrors[1].accessibilityIdentifier = "twin_mirror_b"
    first.accessibilityIdentifier = "twin_field"
    second.accessibilityIdentifier = "twin_field"
    let fields = [first, second] + groups.flatMap { [$0.own, $0.other] }
    for (f, start) in zip(fields, ["twin-a-zq", "twin-b-zq", "twin-c-zq", "twin-d-zq", "twin-e-zq", "twin-f-zq"]) {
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
    let column = UIStackView(arrangedSubviews: [spacer, first, second, groupMirrors()] + groups.flatMap { [$0.row, $0.other] })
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

  /// side by side, so that the groups stay above the keyboard
  private func groupMirrors() -> UIStackView {
    let line = UIStackView(arrangedSubviews: groups.flatMap { [$0.ownMirror, $0.otherMirror] })
    line.distribution = .fillEqually
    return line
  }

  private func moveLow() {
    high?.isActive = false
    low?.isActive = true
  }

  private func show() {
    mirrors[0].text = first.text
    mirrors[1].text = second.text
    for g in groups {
      g.ownMirror.text = g.own.text
      g.otherMirror.text = g.other.text
    }
  }
}

/// A frame, its input drawn over its leading part, and a second input that has
/// the frame's identifier.
@MainActor
private final class FrameGroup {
  let row = UIView()
  let own = UITextField()
  let other = UITextField()
  let ownMirror = UILabel()
  let otherMirror = UILabel()

  init(_ identifier: String, _ label: String, mirrors: String, shareOfWidth: CGFloat) {
    let frame = UIView()
    frame.isAccessibilityElement = true
    frame.accessibilityIdentifier = identifier
    frame.accessibilityLabel = label
    frame.backgroundColor = .systemGray5
    other.accessibilityIdentifier = identifier
    ownMirror.accessibilityIdentifier = "\(mirrors)_own"
    otherMirror.accessibilityIdentifier = "\(mirrors)_other"
    for mirror in [ownMirror, otherMirror] { mirror.font = .systemFont(ofSize: 12) }
    for v in [frame, own] {
      v.translatesAutoresizingMaskIntoConstraints = false
      row.addSubview(v)
    }
    NSLayoutConstraint.activate([
      frame.topAnchor.constraint(equalTo: row.topAnchor),
      frame.bottomAnchor.constraint(equalTo: row.bottomAnchor),
      frame.leadingAnchor.constraint(equalTo: row.leadingAnchor),
      frame.trailingAnchor.constraint(equalTo: row.trailingAnchor),
      own.topAnchor.constraint(equalTo: row.topAnchor, constant: 8),
      own.bottomAnchor.constraint(equalTo: row.bottomAnchor, constant: -8),
      own.leadingAnchor.constraint(equalTo: row.leadingAnchor, constant: 8),
      own.widthAnchor.constraint(equalTo: row.widthAnchor, multiplier: shareOfWidth),
    ])
  }
}
