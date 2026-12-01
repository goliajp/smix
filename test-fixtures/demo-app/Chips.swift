import UIKit

/// A row of filter chips in a horizontal scroll view shorter than they
/// are, as a consumer's device list has: each chip 44 high, its touch
/// area, in a scroll view 36 high, its look, so 4 points above and below
/// every chip are cut away. A tap on `chip-offline` counts in `chip-taps`.
final class ChipsController: UIViewController {
  private var taps = 0
  private let count = UILabel()

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    let scroller = UIScrollView()
    scroller.showsHorizontalScrollIndicator = false
    let row = UIStackView()
    row.axis = .horizontal
    row.spacing = 8
    for name in ["All", "Online", "Offline"] {
      let chip = UIButton(type: .system)
      chip.setTitle(name, for: .normal)
      chip.backgroundColor = .secondarySystemBackground
      chip.accessibilityIdentifier = "chip-\(name.lowercased())"
      chip.translatesAutoresizingMaskIntoConstraints = false
      chip.widthAnchor.constraint(equalToConstant: 72).isActive = true
      chip.heightAnchor.constraint(equalToConstant: 44).isActive = true
      if name == "Offline" {
        chip.addAction(UIAction { [weak self] _ in self?.tapped() }, for: .touchUpInside)
      }
      row.addArrangedSubview(chip)
    }
    count.text = "offline taps: 0"
    count.accessibilityIdentifier = "chip-taps"
    for v in [scroller, row, count] as [UIView] { v.translatesAutoresizingMaskIntoConstraints = false }
    scroller.addSubview(row)
    view.addSubview(scroller)
    view.addSubview(count)
    NSLayoutConstraint.activate([
      scroller.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 60),
      scroller.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      scroller.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      scroller.heightAnchor.constraint(equalToConstant: 36),
      // the chips stand 4 points out of the scroll view at the top and the bottom
      row.centerYAnchor.constraint(equalTo: scroller.frameLayoutGuide.centerYAnchor),
      row.leadingAnchor.constraint(equalTo: scroller.contentLayoutGuide.leadingAnchor, constant: 16),
      row.trailingAnchor.constraint(equalTo: scroller.contentLayoutGuide.trailingAnchor, constant: -16),
      count.topAnchor.constraint(equalTo: scroller.bottomAnchor, constant: 40),
      count.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 24),
    ])
  }

  private func tapped() {
    taps += 1
    count.text = "offline taps: \(taps)"
  }
}
