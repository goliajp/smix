import UIKit

/// `-write-pref`: writes one preference at launch, `fixture-written`, and
/// shows in the label `pref-read-back` what the app reads back for it. The
/// value is new at every launch, so one found on disk or through `defaults`
/// that equals the label was written by this launch and none before it.
/// `-pref-value <value>` writes that value instead.
/// `pref-before-write` shows what the app read before it wrote: after its
/// data was cleared, a value there is one that something still kept.
///
/// The labels are what this process sees, which cfprefsd can answer from
/// memory: they say nothing about whether the plist is on disk. Both are in
/// `Documents/pref-seen.json` too, with the launch's own `at`, for a reader
/// that has no runner.
final class WritesAPrefController: UIViewController {
  // not the switch's own name: `-name value` on the command line is itself
  // read back through UserDefaults, ahead of anything written
  private let key = "fixture-written"

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    let defaults = UserDefaults.standard
    let at = "\(Int(Date().timeIntervalSince1970 * 1000))"
    let before = defaults.string(forKey: key)
    let words = CommandLine.arguments
    let asked = words.firstIndex(of: "-pref-value").flatMap { words.indices.contains($0 + 1) ? words[$0 + 1] : nil }
    defaults.set(asked ?? "written-\(at)", forKey: key)
    defaults.synchronize()
    let readBack = defaults.string(forKey: key)
    show("pref-read-back", readBack ?? "nothing read back", below: 0)
    show("pref-before-write", before ?? "nothing read back", below: 40)
    keep(["at": at, "before": before as Any, "readBack": readBack as Any].compactMapValues { $0 as? String })
  }

  private func keep(_ seen: [String: String]) {
    let documents = URL.documentsDirectory
    try? FileManager.default.createDirectory(at: documents, withIntermediateDirectories: true)
    try? JSONEncoder().encode(seen).write(to: documents.appending(path: "pref-seen.json"), options: .atomic)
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
