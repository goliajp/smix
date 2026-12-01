import UIKit

/// A row of filter chips in a horizontal scroll view shorter than they
/// are, as a consumer's device list has: each chip 44 high, its touch
/// area, in a scroll view 36 high, its look, so 4 points above and below
/// every chip are cut away. A tap on `chip-offline` counts in `chip-taps`.
/// The row runs past the screen's right edge, so `chip-dwell time` shows
/// only its left part, under a fade drawn over the scroll view's right end
/// (a view that takes no touches); a tap on it counts in `chip-dwell-taps`.
final class ChipsController: UIViewController {
  private var taps = 0
  private var dwellTaps = 0
  private let count = UILabel()
  private let dwellCount = UILabel()

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    let scroller = UIScrollView()
    scroller.showsHorizontalScrollIndicator = false
    let row = UIStackView()
    row.axis = .horizontal
    row.spacing = 8
    for name in ["All", "Online", "Offline", "Counting", "Dwell Time"] {
      let chip = UIButton(type: .system)
      chip.setTitle(name, for: .normal)
      chip.backgroundColor = .secondarySystemBackground
      chip.accessibilityIdentifier = "chip-\(name.lowercased())"
      chip.translatesAutoresizingMaskIntoConstraints = false
      chip.widthAnchor.constraint(equalToConstant: 80).isActive = true
      chip.heightAnchor.constraint(equalToConstant: 44).isActive = true
      if name == "Offline" {
        chip.addAction(UIAction { [weak self] _ in self?.tapped() }, for: .touchUpInside)
      }
      if name == "Dwell Time" {
        chip.addAction(UIAction { [weak self] _ in self?.dwellTapped() }, for: .touchUpInside)
      }
      row.addArrangedSubview(chip)
    }
    count.text = "offline taps: 0"
    count.accessibilityIdentifier = "chip-taps"
    dwellCount.text = "dwell taps: 0"
    dwellCount.accessibilityIdentifier = "chip-dwell-taps"
    let fade = FadeView()
    fade.isUserInteractionEnabled = false
    for v in [scroller, row, count, dwellCount, fade] as [UIView] {
      v.translatesAutoresizingMaskIntoConstraints = false
    }
    scroller.addSubview(row)
    view.addSubview(scroller)
    view.addSubview(fade)
    view.addSubview(count)
    view.addSubview(dwellCount)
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
      dwellCount.topAnchor.constraint(equalTo: count.bottomAnchor, constant: 16),
      dwellCount.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 24),
      fade.trailingAnchor.constraint(equalTo: scroller.trailingAnchor),
      fade.topAnchor.constraint(equalTo: scroller.topAnchor),
      fade.bottomAnchor.constraint(equalTo: scroller.bottomAnchor),
      fade.widthAnchor.constraint(equalToConstant: 48),
    ])
  }

  private func dwellTapped() {
    dwellTaps += 1
    dwellCount.text = "dwell taps: \(dwellTaps)"
  }

  private func tapped() {
    taps += 1
    count.text = "offline taps: \(taps)"
  }
}

/// A fade from clear to the background, drawn over the end of a row.
final class FadeView: UIView {
  override class var layerClass: AnyClass { CAGradientLayer.self }

  override func layoutSubviews() {
    super.layoutSubviews()
    let g = layer as! CAGradientLayer
    g.colors = [UIColor.systemBackground.withAlphaComponent(0).cgColor, UIColor.systemBackground.cgColor]
    g.startPoint = CGPoint(x: 0, y: 0.5)
    g.endPoint = CGPoint(x: 1, y: 0.5)
  }
}
