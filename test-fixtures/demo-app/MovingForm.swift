import UIKit

/// Three text fields below the line the keyboard comes up to, in a scroll
/// view that moves the focused one above it. The middle field has no
/// identifier, no label and no placeholder: what tells it apart is its
/// place, and that place changes when it takes the focus. `mv_mirror` shows
/// its text.
final class MovingFormController: UIViewController {
  private let scroll = AboveKeyboardScrollView()
  private let mirror = UILabel()
  private let middle = UITextField()

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    mirror.accessibilityIdentifier = "mv_mirror"
    let above = UITextField()
    above.accessibilityIdentifier = "mv_above"
    let below = UITextField()
    below.accessibilityIdentifier = "mv_below"
    for (f, start) in [(above, "up-keep-zq"), (middle, "mv-old-zq"), (below, "dn-keep-zq")] {
      f.text = start
      f.borderStyle = .roundedRect
      f.autocorrectionType = .no
      f.autocapitalizationType = .none
      f.spellCheckingType = .no
      f.heightAnchor.constraint(equalToConstant: 36).isActive = true
    }
    middle.addAction(UIAction { [weak self] _ in self?.show() }, for: .editingChanged)
    show()

    let spacer = UIView()
    let column = UIStackView(arrangedSubviews: [spacer, above, middle, below])
    column.axis = .vertical
    column.spacing = 12
    for v in [mirror, scroll, column] { v.translatesAutoresizingMaskIntoConstraints = false }
    view.addSubview(mirror)
    view.addSubview(scroll)
    scroll.addSubview(column)
    NSLayoutConstraint.activate([
      mirror.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 8),
      mirror.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 20),
      mirror.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -20),
      mirror.heightAnchor.constraint(equalToConstant: 24),
      scroll.topAnchor.constraint(equalTo: mirror.bottomAnchor, constant: 8),
      scroll.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      scroll.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      scroll.bottomAnchor.constraint(equalTo: view.bottomAnchor),
      column.topAnchor.constraint(equalTo: scroll.contentLayoutGuide.topAnchor),
      column.bottomAnchor.constraint(equalTo: scroll.contentLayoutGuide.bottomAnchor),
      column.leadingAnchor.constraint(equalTo: scroll.frameLayoutGuide.leadingAnchor, constant: 20),
      column.trailingAnchor.constraint(equalTo: scroll.frameLayoutGuide.trailingAnchor, constant: -20),
      // the fields start where a phone's keyboard already covers the screen
      spacer.heightAnchor.constraint(equalTo: view.heightAnchor, multiplier: 0.6),
    ])
  }

  private func show() { mirror.text = middle.text }
}

/// A scroll view that moves the focused field above the keyboard.
final class AboveKeyboardScrollView: UIScrollView {
  init() {
    super.init(frame: .zero)
    NotificationCenter.default.addObserver(
      self, selector: #selector(keyboardMoved), name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
  }

  required init?(coder: NSCoder) { nil }

  @objc private func keyboardMoved(_ note: Notification) {
    guard let end = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect, let around = superview
    else { return }
    let covered = max(0, frame.maxY - around.convert(end, from: nil).minY)
    contentInset.bottom = covered
    guard covered > 0, let focused = firstFocused else { return }
    // scrollRectToVisible measures against the whole bounds, so a field under the keyboard counts as visible and
    // nothing moves; the offset is set from the part the keyboard leaves, at once, so the move is over before typing
    let rect = focused.convert(focused.bounds, to: self).insetBy(dx: 0, dy: -8)
    let shown = bounds.height - covered
    guard rect.maxY > contentOffset.y + shown else { return }
    setContentOffset(CGPoint(x: contentOffset.x, y: rect.maxY - shown), animated: false)
  }
}

extension UIView {
  fileprivate var firstFocused: UIView? {
    if isFirstResponder { return self }
    for v in subviews { if let f = v.firstFocused { return f } }
    return nil
  }
}
