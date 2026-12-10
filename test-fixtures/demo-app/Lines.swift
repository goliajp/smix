import SwiftUI
import UIKit

/// `-lines`: elements whose accessibility label runs over several lines,
/// and a button, its title two lines too, that takes them all away.
///
/// Four of a kind an app builds them with: a UIKit label with no
/// identifier, a UIKit label with one, a label inside a table row, and a
/// SwiftUI text. `lines-status` is the app's own word on whether they are
/// on screen, so "found" and "gone" can each be held against it, and a
/// tap on the button by its title against the change.
final class LinesController: UIViewController, UITableViewDataSource {
  static let plain = "Clockwise: In (+1)\nCounter-clockwise: Out (-1)\nTrigger point: Feet"
  static let tagged = "Tagged: first\nTagged: second"
  static let row = "Row: upper\nRow: lower"
  static let swift = "Swift: above\nSwift: below"
  static let remove = "Remove\nthe lines"

  private let status = UILabel()
  private let stack = UIStackView()
  private let table = UITableView(frame: .zero, style: .plain)
  private var removable: [UIView] = []

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    status.text = "lines shown"
    status.accessibilityIdentifier = "lines-status"

    let plain = label(Self.plain)
    let tagged = label(Self.tagged)
    tagged.accessibilityIdentifier = "lines-tagged"

    table.dataSource = self
    table.rowHeight = 72
    table.isScrollEnabled = false
    table.register(UITableViewCell.self, forCellReuseIdentifier: "row")
    table.heightAnchor.constraint(equalToConstant: 72).isActive = true

    let hosted = UIHostingController(rootView: Text(Self.swift).multilineTextAlignment(.leading))
    addChild(hosted)
    hosted.didMove(toParent: self)

    let remove = UIButton(type: .system)
    remove.setTitle(Self.remove, for: .normal)
    remove.titleLabel?.numberOfLines = 0
    remove.titleLabel?.textAlignment = .center
    remove.accessibilityIdentifier = "lines-remove"
    remove.addAction(UIAction { [weak self] _ in self?.takeAway() }, for: .touchUpInside)

    removable = [plain, tagged, table, hosted.view]
    stack.axis = .vertical
    stack.spacing = 16
    stack.alignment = .fill
    for v in [status, remove] + removable { stack.addArrangedSubview(v) }
    stack.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(stack)
    NSLayoutConstraint.activate([
      stack.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 16),
      stack.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      stack.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
    ])
  }

  private func label(_ text: String) -> UILabel {
    let l = UILabel()
    l.text = text
    l.numberOfLines = 0
    return l
  }

  private func takeAway() {
    for v in removable {
      stack.removeArrangedSubview(v)
      v.removeFromSuperview()
    }
    status.text = "lines removed"
  }

  func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int { 1 }

  func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
    let cell = tableView.dequeueReusableCell(withIdentifier: "row", for: indexPath)
    cell.contentView.subviews.forEach { $0.removeFromSuperview() }
    let l = label(Self.row)
    l.frame = cell.contentView.bounds.insetBy(dx: 16, dy: 0)
    l.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    cell.contentView.addSubview(l)
    return cell
  }
}
