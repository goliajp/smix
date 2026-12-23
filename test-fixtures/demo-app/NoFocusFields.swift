import UIKit

/// Things a fill can name that are no ordinary text field, above the line
/// the keyboard comes up to: web inputs, a button that opens a view taking
/// keys (`open_key_box`), one that opens a 1-point text field
/// (`open_hidden`), a button that becomes a focused field at its own frame
/// (`swap_button`) and one that goes away while another field takes the
/// focus (`vanish_button`).
///
/// `nf_other` is an ordinary field. Every text it starts with is not the
/// start of anything a check types. `swap_reset` puts the two buttons back,
/// `reset_all` the whole screen.
final class NoFocusFieldsController: UIViewController {
  private let web = WebInputs()
  private let box = KeyInputBox()
  private let boxText = NoFocusFieldsController.label("key_box_mirror")
  private let boxDeletes = NoFocusFieldsController.label("key_box_deletes")
  private let boxInserts = NoFocusFieldsController.label("key_box_inserts")
  private let hidden = UITextField()
  private let hiddenText = NoFocusFieldsController.label("hidden_mirror")
  private let other = UITextField()
  private let swapRow = UIStackView()
  private let swapped = UITextField()
  private lazy var swap = button("swap_button", "swap") { $0.swapIn() }
  private lazy var vanish = button("vanish_button", "vanish") { $0.vanishNow() }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    let title = Self.label("nf_title")
    title.text = "no field here"
    plain(hidden)
    hidden.addAction(UIAction { [weak self] _ in self?.showHidden() }, for: .editingChanged)
    plain(other, id: "nf_other")
    plain(swapped, id: "swap_field")
    box.onChange = { [weak self] in self?.showBox() }

    let opens = row([
      button("open_key_box", "key box") { $0.box.becomeFirstResponder() },
      button("open_hidden", "hidden") { $0.hidden.becomeFirstResponder() },
      button("reset_all", "reset") { $0.resetAll() },
    ])
    swapRow.axis = .horizontal
    swapRow.spacing = 8
    swapRow.distribution = .fillEqually
    let swaps = row([swapRow, button("swap_reset", "swap reset") { $0.resetSwap() }])
    let column = UIStackView(arrangedSubviews: [
      title, web, opens, row([boxText, boxDeletes, boxInserts]), hiddenText, other, swaps, box, hidden,
    ])
    column.axis = .vertical
    column.alignment = .fill
    column.spacing = 6
    column.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(column)
    NSLayoutConstraint.activate([
      column.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
      column.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
      column.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
      web.heightAnchor.constraint(equalToConstant: 136),
      other.heightAnchor.constraint(equalToConstant: 36),
      swaps.heightAnchor.constraint(equalToConstant: 36),
      box.heightAnchor.constraint(equalToConstant: 12),
      hidden.heightAnchor.constraint(equalToConstant: 1),
    ])
    hold()
    resetSwap()
  }

  private func hold() {
    box.hold("box-old-zq")
    hidden.text = "hid-old-zq"
    showHidden()
    other.text = "keep-me-zq"
  }

  private func resetAll() {
    view.endEditing(true)
    box.resignFirstResponder()
    hold()
    resetSwap()
    web.load()
  }

  private func resetSwap() {
    swapRow.arrangedSubviews.forEach { $0.removeFromSuperview() }
    swapped.text = ""
    swapRow.addArrangedSubview(swap)
    swapRow.addArrangedSubview(vanish)
  }

  private func swapIn() {
    swap.removeFromSuperview()
    swapRow.insertArrangedSubview(swapped, at: 0)
    swapped.becomeFirstResponder()
  }

  private func vanishNow() {
    vanish.removeFromSuperview()
    other.becomeFirstResponder()
  }

  private func showBox() {
    boxText.text = box.text
    boxDeletes.text = "deletes \(box.deletes)"
    boxInserts.text = "inserts \(box.inserts)"
  }

  private func showHidden() { hiddenText.text = hidden.text }

  private func plain(_ f: UITextField, id: String? = nil) {
    f.accessibilityIdentifier = id
    f.borderStyle = id == nil ? .none : .roundedRect
    f.autocorrectionType = .no
    f.autocapitalizationType = .none
    f.spellCheckingType = .no
  }

  private func row(_ views: [UIView]) -> UIStackView {
    let row = UIStackView(arrangedSubviews: views)
    row.axis = .horizontal
    row.spacing = 8
    row.distribution = .fillEqually
    return row
  }

  private func button(
    _ id: String, _ words: String, _ action: @escaping (NoFocusFieldsController) -> Void
  ) -> UIButton {
    let b = UIButton(
      configuration: .gray(), primaryAction: UIAction(title: words) { [weak self] _ in self.map(action) })
    b.accessibilityIdentifier = id
    return b
  }

  private static func label(_ id: String) -> UILabel {
    let l = UILabel()
    l.accessibilityIdentifier = id
    return l
  }
}
