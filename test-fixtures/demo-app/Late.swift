import UIKit

/// `-late`: controls that come a while after a button asks for them, for
/// reading when a tap that looks for one saw it and what it touched.
///
/// Each start button brings its own subject `-late-ms <ms>` after the press
/// (3000 without it); what the press before brought is taken away first:
/// - `late-start-button`: the button `late-button`
/// - `late-start-text`: the text `late-text`, which counts taps
/// - `late-start-twin`: at once a container named `late-twin`, and after the
///   delay a button of the same name at its right end, away from its centre
/// - `late-start-cover`: at once a cover over `late-covered`, a button that is
///   there from the start; it fades for the delay and is then gone
///
/// `late-counts` is the touches each got. `late-asked` and `late-came` are
/// when the last start was pressed and when its subject had come, in
/// milliseconds since 1970: the clock the runner's log lines carry.
final class LateController: UIViewController {
  private let delayMs = RewritingFieldsController.argument("-late-ms").flatMap(Int.init) ?? 3000
  /// the start in force: what an earlier one still had to bring is dropped
  private var press = 0
  private var counts: [String: Int] = [:]
  private let said = UILabel()
  private let asked = UILabel()
  private let came = UILabel()
  private let button = LateController.row()
  private let text = LateController.row()
  private let twin = LateController.row()
  private let covered = LateController.row()

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    said.accessibilityIdentifier = "late-counts"
    asked.accessibilityIdentifier = "late-asked"
    came.accessibilityIdentifier = "late-came"
    asked.text = "asked 0"
    came.text = "came 0"
    count(nil)
    pressable("late-covered", counts: "covered", in: covered)

    let column = UIStackView(arrangedSubviews: [
      said, asked, came,
      start("button", empties: button) { [unowned self] in after { self.pressable("late-button", counts: "button", in: self.button) } },
      button,
      start("text", empties: text) { [unowned self] in after { self.lateText() } },
      text,
      start("twin", empties: twin) { [unowned self] in
        container()
        after { self.pressable("late-twin", counts: "twin", in: self.twin, width: 60) }
      },
      twin,
      start("cover") { [unowned self] in cover() },
      covered,
    ])
    column.axis = .vertical
    column.spacing = 12
    column.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(column)
    NSLayoutConstraint.activate([
      column.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 20),
      column.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 20),
      column.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -20),
    ])
  }

  private static func row() -> UIView {
    let row = UIView()
    row.heightAnchor.constraint(equalToConstant: 48).isActive = true
    return row
  }

  private static func now() -> Int { Int(Date().timeIntervalSince1970 * 1000) }

  private func count(_ what: String?) {
    if let what { counts[what, default: 0] += 1 }
    said.text = ["button", "text", "container", "twin", "covered"]
      .map { "\($0) \(counts[$0, default: 0])" }.joined(separator: ", ")
  }

  private func start(_ what: String, empties row: UIView? = nil, _ go: @escaping () -> Void) -> UIButton {
    let start = UIButton(type: .system)
    start.setTitle("Start \(what)", for: .normal)
    start.accessibilityIdentifier = "late-start-\(what)"
    start.addAction(UIAction { [weak self] _ in
      self?.press += 1
      row?.subviews.forEach { $0.removeFromSuperview() }
      self?.asked.text = "asked \(Self.now())"
      self?.came.text = "came 0"
      go()
    }, for: .touchUpInside)
    return start
  }

  private func after(_ bring: @escaping () -> Void) {
    let press = self.press
    DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(delayMs)) { [weak self] in
      guard let self, self.press == press else { return }
      bring()
      came.text = "came \(Self.now())"
    }
  }

  private func pressable(_ id: String, counts what: String, in row: UIView, width: CGFloat? = nil) {
    let press = UIButton(type: .system)
    press.setTitle("Press", for: .normal)
    press.accessibilityIdentifier = id
    press.addAction(UIAction { [weak self] _ in self?.count(what) }, for: .touchUpInside)
    fill(row, with: press, width: width)
  }

  private func lateText() {
    let label = UILabel()
    label.text = "late text"
    label.accessibilityIdentifier = "late-text"
    label.isUserInteractionEnabled = true
    label.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(textTapped)))
    fill(text, with: label)
  }

  private func container() {
    twin.accessibilityIdentifier = "late-twin"
    twin.backgroundColor = .secondarySystemBackground
    if twin.gestureRecognizers?.isEmpty ?? true {
      twin.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(containerTapped)))
    }
    // an empty view is not in the accessibility tree; one that holds something is
    let word = UILabel()
    word.text = "container"
    fill(twin, with: word, width: 120, trailing: false)
  }

  private func cover() {
    covered.subviews.filter { !($0 is UIButton) }.forEach { $0.removeFromSuperview() }
    let press = self.press
    let over = UIView()
    over.backgroundColor = .systemGray
    over.isAccessibilityElement = true
    over.accessibilityLabel = "cover"
    over.accessibilityIdentifier = "late-cover"
    fill(covered, with: over)
    UIView.animate(withDuration: Double(delayMs) / 1000, delay: 0, options: .curveLinear) {
      over.alpha = 0.3
    } completion: { [weak self] _ in
      over.removeFromSuperview()
      guard let self, self.press == press else { return }
      came.text = "came \(Self.now())"
    }
  }

  private func fill(
    _ row: UIView, with inside: UIView, width: CGFloat? = nil, trailing: Bool = true
  ) {
    inside.translatesAutoresizingMaskIntoConstraints = false
    row.addSubview(inside)
    var pins = [
      inside.topAnchor.constraint(equalTo: row.topAnchor),
      inside.bottomAnchor.constraint(equalTo: row.bottomAnchor),
    ]
    if let width { pins.append(inside.widthAnchor.constraint(equalToConstant: width)) }
    if width == nil || !trailing { pins.append(inside.leadingAnchor.constraint(equalTo: row.leadingAnchor)) }
    if width == nil || trailing { pins.append(inside.trailingAnchor.constraint(equalTo: row.trailingAnchor)) }
    NSLayoutConstraint.activate(pins)
  }

  @objc private func textTapped() { count("text") }
  @objc private func containerTapped() { count("container") }
}

/// `-far`: the button `far-target` `-far-screens <n>` screens below the top of
/// one scroll view (40 without it), with nothing lazy above it, for swipes
/// that have to go on. `far-count` counts its presses and stays on the screen.
final class FarController: UIViewController {
  private var presses = 0

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    let screens = RewritingFieldsController.argument("-far-screens").flatMap(Double.init) ?? 40
    let count = UILabel()
    count.text = "presses 0"
    count.accessibilityIdentifier = "far-count"
    let scroll = UIScrollView()
    scroll.accessibilityIdentifier = "far-scroll"
    let target = UIButton(type: .system)
    target.setTitle("Far target", for: .normal)
    target.accessibilityIdentifier = "far-target"
    target.addAction(UIAction { [weak self] _ in
      guard let self else { return }
      presses += 1
      count.text = "presses \(presses)"
    }, for: .touchUpInside)
    for v in [count, scroll] {
      v.translatesAutoresizingMaskIntoConstraints = false
      view.addSubview(v)
    }
    target.translatesAutoresizingMaskIntoConstraints = false
    scroll.addSubview(target)
    let content = scroll.contentLayoutGuide
    NSLayoutConstraint.activate([
      count.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 8),
      count.centerXAnchor.constraint(equalTo: view.centerXAnchor),
      scroll.topAnchor.constraint(equalTo: count.bottomAnchor, constant: 8),
      scroll.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      scroll.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      scroll.bottomAnchor.constraint(equalTo: view.bottomAnchor),
      content.widthAnchor.constraint(equalTo: scroll.frameLayoutGuide.widthAnchor),
      target.topAnchor.constraint(
        equalTo: content.topAnchor, constant: screens * UIScreen.main.bounds.height),
      target.centerXAnchor.constraint(equalTo: content.centerXAnchor),
      target.heightAnchor.constraint(equalToConstant: 48),
      target.bottomAnchor.constraint(equalTo: content.bottomAnchor, constant: -400),
    ])
  }
}
