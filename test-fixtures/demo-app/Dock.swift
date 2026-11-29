import UIKit

/// A floating button that docks itself at the screen's right edge when
/// idle, as a consumer's assistant button does: wholly on screen after
/// `dock-wake` is tapped, then two seconds later slid so that 40% of it is
/// past the edge. It stays visible the whole time; only how much of it
/// shows changes.
final class DockController: UIViewController {
  private let fab = UIButton(type: .system)
  private let wake = UIButton(type: .system)
  private var docked: NSLayoutConstraint!
  private var shown: NSLayoutConstraint!
  private var timer: Timer?

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    fab.setTitle("M", for: .normal)
    fab.backgroundColor = .systemBlue
    fab.setTitleColor(.white, for: .normal)
    fab.accessibilityIdentifier = "dock-fab"
    wake.setTitle("wake", for: .normal)
    wake.accessibilityIdentifier = "dock-wake"
    wake.addAction(UIAction { [weak self] _ in self?.show() }, for: .touchUpInside)
    for v in [fab, wake] as [UIView] {
      v.translatesAutoresizingMaskIntoConstraints = false
      view.addSubview(v)
    }
    // 40 of its 100 points past the edge when docked
    docked = fab.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: 40)
    shown = fab.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -8)
    NSLayoutConstraint.activate([
      fab.centerYAnchor.constraint(equalTo: view.centerYAnchor),
      fab.widthAnchor.constraint(equalToConstant: 100),
      fab.heightAnchor.constraint(equalToConstant: 100),
      docked,
      wake.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -40),
      wake.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 24),
    ])
  }

  private func show() {
    timer?.invalidate()
    docked.isActive = false
    shown.isActive = true
    view.layoutIfNeeded()
    timer = Timer.scheduledTimer(withTimeInterval: 2.0, repeats: false) { [weak self] _ in
      guard let self else { return }
      self.shown.isActive = false
      self.docked.isActive = true
      self.view.layoutIfNeeded()
    }
  }
}
