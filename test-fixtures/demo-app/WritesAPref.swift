import UIKit

/// `-write-pref`: writes one preference at launch, `fixture-written`, and
/// shows in the label `pref-read-back` what the app reads back for it. The
/// value is new at every launch, so one found on disk or through `defaults`
/// that equals the label was written by this launch and none before it.
/// `pref-before-write` shows what the app read before it wrote: after its
/// data was cleared, a value there is one that something still kept.
///
/// The label is what this process sees, which cfprefsd can answer from
/// memory: it says nothing about whether the plist is on disk.
final class WritesAPrefController: UIViewController {
  // not the switch's own name: `-name value` on the command line is itself
  // read back through UserDefaults, ahead of anything written
  private let key = "fixture-written"

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    let defaults = UserDefaults.standard
    let before = defaults.string(forKey: key) ?? "nothing read back"
    defaults.set("written-\(Int(Date().timeIntervalSince1970 * 1000))", forKey: key)
    defaults.synchronize()
    show("pref-read-back", defaults.string(forKey: key) ?? "nothing read back", below: 0)
    show("pref-before-write", before, below: 40)
  }

  private func show(_ id: String, _ text: String, below: CGFloat) {
    let label = UILabel()
    label.accessibilityIdentifier = id
    label.text = text
    label.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(label)
    NSLayoutConstraint.activate([
      label.centerXAnchor.constraint(equalTo: view.centerXAnchor),
      label.centerYAnchor.constraint(equalTo: view.centerYAnchor, constant: below),
    ])
  }
}
