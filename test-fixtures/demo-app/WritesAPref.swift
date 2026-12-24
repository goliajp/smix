import UIKit

/// `-write-pref`: writes one preference at launch, `fixture-written`, and
/// shows in the label `pref-read-back` what the app reads back for it. The
/// value is new at every launch, so one found on disk or through `defaults`
/// that equals the label was written by this launch and none before it.
/// `-pref-value <value>` writes that value instead. A second key,
/// `fixture-second`, always gets the same word; `-pref-language <code>` makes
/// that the app's own `AppleLanguages`.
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
    let secondBefore = defaults.string(forKey: "fixture-second")
    defaults.set(word(after: "-pref-value") ?? "written-\(at)", forKey: key)
    defaults.set("second", forKey: "fixture-second")
    if let code = word(after: "-pref-language") { defaults.set([code], forKey: "AppleLanguages") }
    defaults.synchronize()
    let readBack = defaults.string(forKey: key)
    show("pref-read-back", readBack ?? "nothing read back", below: 0)
    show("pref-before-write", before ?? "nothing read back", below: 40)
    keep(["at": at, "before": before, "readBack": readBack, "secondBefore": secondBefore].compactMapValues { $0 })
  }

  private func word(after name: String) -> String? {
    let words = CommandLine.arguments
    guard let i = words.firstIndex(of: name), words.indices.contains(i + 1) else { return nil }
    return words[i + 1]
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
