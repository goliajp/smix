import UIKit

/// `-write-pref`: writes one preference at launch, `fixture-written`, and
/// shows in the label `pref-read-back` what the app reads back for it. The
/// value is new at every launch, so one found on disk or through `defaults`
/// that equals the label was written by this launch and none before it.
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
    defaults.set("written-\(Int(Date().timeIntervalSince1970 * 1000))", forKey: key)
    defaults.synchronize()
    let readBack = UILabel()
    readBack.accessibilityIdentifier = "pref-read-back"
    readBack.text = defaults.string(forKey: key) ?? "nothing read back"
    readBack.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(readBack)
    NSLayoutConstraint.activate([
      readBack.centerXAnchor.constraint(equalTo: view.centerXAnchor),
      readBack.centerYAnchor.constraint(equalTo: view.centerYAnchor),
    ])
  }
}
