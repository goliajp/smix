import UIKit

/// A view the focus system can land on. A plain view is not focusable; this
/// one says it is, shows the halo, and tells the screen when focus arrives.
final class FocusBox: UIView {
  var onPress: ((UIPress) -> Void)?

  init(name: String, group: String) {
    super.init(frame: .zero)
    backgroundColor = .systemGray5
    layer.cornerRadius = 8
    isAccessibilityElement = true
    accessibilityLabel = name
    accessibilityIdentifier = "hk_\(name)"
    accessibilityTraits = .button
    focusGroupIdentifier = group
    focusEffect = UIFocusHaloEffect()
    let label = UILabel()
    label.text = name
    label.translatesAutoresizingMaskIntoConstraints = false
    addSubview(label)
    NSLayoutConstraint.activate([
      label.centerXAnchor.constraint(equalTo: centerXAnchor),
      label.centerYAnchor.constraint(equalTo: centerYAnchor),
      heightAnchor.constraint(equalToConstant: 56),
    ])
  }

  required init?(coder: NSCoder) { fatalError("not built from a nib") }

  override var canBecomeFocused: Bool { true }

  override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
    presses.forEach { onPress?($0) }
    super.pressesBegan(presses, with: event)
  }
}

/// What a hardware keyboard does to an app that follows the focus system:
/// three focusable views each in its own focus group (Tab moves between
/// groups), a row of three in one group (arrows move inside a group), a text
/// field, a button Return triggers through a key command, and a layer Escape
/// closes through a key command. Every label is the app's own record of what
/// it received, so a test reads the result without asking the accessibility
/// tree who has focus; the same record is written to Documents/hk_state.json,
/// with whether the screen has a focus system at all (`focusSystem`: it has
/// one only while a hardware keyboard is connected). The record is rewritten
/// when the app receives something, so tap reset to read it fresh.
final class HardwareKeysController: UIViewController, UITextFieldDelegate {
  private let focus = UILabel()
  private let counts = UILabel()
  private let pressed = UILabel()
  private let fieldEcho = UILabel()
  private let keyboard = UILabel()
  private let field = UITextField()
  private var returns = 0
  private var escapes = 0
  private var buttonPresses = 0
  private var selects = 0
  private var submits = 0
  private var layerOpen = false
  private var keyboardShown = false
  private var focusedName = "none"
  private var presses: [String] = []
  private var layer: HardwareKeysLayer?

  override var canBecomeFirstResponder: Bool { true }

  override var keyCommands: [UIKeyCommand]? {
    [UIKeyCommand(input: "\r", modifierFlags: [], action: #selector(returnPressed))]
  }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    for (label, id) in [
      (focus, "hk_focus"), (counts, "hk_counts"), (pressed, "hk_pressed"),
      (fieldEcho, "hk_field_echo"), (keyboard, "hk_keyboard"),
    ] {
      label.accessibilityIdentifier = id
      label.numberOfLines = 0
      label.font = .monospacedSystemFont(ofSize: 13, weight: .regular)
    }

    let one = box("one", group: "hk.group.one")
    let two = box("two", group: "hk.group.two")
    let three = box("three", group: "hk.group.three")
    let row = UIStackView(arrangedSubviews: ["a", "b", "c"].map { box("row_\($0)", group: "hk.group.row") })
    row.axis = .horizontal
    row.spacing = 12
    row.distribution = .fillEqually

    field.borderStyle = .roundedRect
    field.placeholder = "search"
    field.accessibilityIdentifier = "hk_field"
    field.autocorrectionType = .no
    field.autocapitalizationType = .none
    field.delegate = self
    field.addAction(UIAction { [weak self] _ in self?.show() }, for: .editingChanged)

    let button = UIButton(type: .system)
    button.setTitle("go", for: .normal)
    button.accessibilityIdentifier = "hk_button"
    button.addAction(UIAction { [weak self] _ in self?.buttonPresses += 1; self?.show() }, for: .primaryActionTriggered)

    let open = UIButton(type: .system)
    open.setTitle("open layer", for: .normal)
    open.accessibilityIdentifier = "hk_open"
    open.addAction(UIAction { [weak self] _ in self?.openLayer() }, for: .primaryActionTriggered)

    let reset = UIButton(type: .system)
    reset.setTitle("reset", for: .normal)
    reset.accessibilityIdentifier = "hk_reset"
    reset.addAction(UIAction { [weak self] _ in self?.reset() }, for: .primaryActionTriggered)

    let column = UIStackView(arrangedSubviews: [
      focus, counts, pressed, fieldEcho, keyboard, one, two, three, row, field, button, open, reset,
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

    let center = NotificationCenter.default
    center.addObserver(forName: UIResponder.keyboardDidShowNotification, object: nil, queue: .main) { [weak self] note in
      let frame = (note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect) ?? .zero
      // a hardware keyboard leaves only the shortcut bar: the frame is short
      self?.keyboardShown = frame.height > 150
      self?.show()
    }
    center.addObserver(forName: UIResponder.keyboardDidHideNotification, object: nil, queue: .main) { [weak self] _ in
      self?.keyboardShown = false
      self?.show()
    }
    show()
  }

  override func viewDidAppear(_ animated: Bool) {
    super.viewDidAppear(animated)
    becomeFirstResponder()
    show()
    if CommandLine.arguments.contains("-hk-layer-open") { openLayer() }
  }

  override func didUpdateFocus(in context: UIFocusUpdateContext, with coordinator: UIFocusAnimationCoordinator) {
    super.didUpdateFocus(in: context, with: coordinator)
    focusedName = name(of: context.nextFocusedItem)
    show()
  }

  override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
    presses.forEach(record)
    super.pressesBegan(presses, with: event)
  }

  func record(_ press: UIPress) {
    if press.type == .select { selects += 1 }
    var word = "type\(press.type.rawValue)"
    if let key = press.key {
      word = "usage\(key.keyCode.rawValue)"
      if key.modifierFlags.contains(.shift) { word += "+shift" }
      if key.modifierFlags.contains(.control) { word += "+control" }
      if key.modifierFlags.contains(.alternate) { word += "+option" }
      if key.modifierFlags.contains(.command) { word += "+command" }
    }
    presses.append(word)
    show()
  }

  func layerClosed(byEscape: Bool) {
    if byEscape { escapes += 1 }
    layerOpen = false
    layer = nil
    becomeFirstResponder()
    show()
  }

  private func box(_ name: String, group: String) -> FocusBox {
    let b = FocusBox(name: name, group: group)
    b.onPress = { [weak self] in self?.record($0) }
    return b
  }

  private func name(of item: UIFocusItem?) -> String {
    guard let view = item as? UIView else { return item == nil ? "none" : "other" }
    return view.accessibilityIdentifier ?? String(describing: type(of: view))
  }

  @objc private func returnPressed() {
    returns += 1
    show()
  }

  private func openLayer() {
    let l = HardwareKeysLayer()
    l.owner = self
    l.modalPresentationStyle = .overFullScreen
    layer = l
    layerOpen = true
    show()
    present(l, animated: false)
  }

  private func reset() {
    returns = 0; escapes = 0; buttonPresses = 0; selects = 0; submits = 0
    presses = []
    field.text = ""
    field.resignFirstResponder()
    becomeFirstResponder()
    show()
  }

  private func show() {
    let text = field.text ?? ""
    focus.text = "focus \(focusedName)"
    counts.text = "return \(returns) escape \(escapes) button \(buttonPresses) select \(selects) submit \(submits) layer \(layerOpen ? "open" : "closed")"
    pressed.text = "pressed " + (presses.isEmpty ? "nothing" : presses.suffix(12).joined(separator: " "))
    fieldEcho.text = "field \(text.count) [\(text.unicodeScalars.map { String($0.value, radix: 16) }.joined(separator: " "))] editing \(field.isFirstResponder)"
    keyboard.text = "keyboard \(keyboardShown ? "shown" : "hidden")"
    let state: [String: Any] = [
      "focus": focusedName, "return": returns, "escape": escapes, "button": buttonPresses,
      "select": selects, "submit": submits, "layer": layerOpen ? "open" : "closed", "pressed": presses,
      "field": text, "editing": field.isFirstResponder, "keyboard": keyboardShown ? "shown" : "hidden",
      "focusSystem": UIFocusSystem.focusSystem(for: view) != nil,
    ]
    let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    if let data = try? JSONSerialization.data(withJSONObject: state, options: [.sortedKeys]) {
      try? data.write(to: docs.appendingPathComponent("hk_state.json"), options: .atomic)
    }
  }

  func textFieldDidBeginEditing(_ textField: UITextField) { show() }
  func textFieldDidEndEditing(_ textField: UITextField) { show() }

  func textFieldShouldReturn(_ textField: UITextField) -> Bool {
    submits += 1
    show()
    return true
  }
}

/// The layer over the screen. It closes on Escape through a key command and
/// on nothing else a keyboard sends, so a closed layer means the command fired.
final class HardwareKeysLayer: UIViewController {
  weak var owner: HardwareKeysController?

  override var canBecomeFirstResponder: Bool { true }

  override var keyCommands: [UIKeyCommand]? {
    [UIKeyCommand(input: UIKeyCommand.inputEscape, modifierFlags: [], action: #selector(escapePressed))]
  }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = UIColor.black.withAlphaComponent(0.4)
    let card = UILabel()
    card.text = "layer"
    card.textAlignment = .center
    card.backgroundColor = .systemBackground
    card.accessibilityIdentifier = "hk_layer"
    card.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(card)
    let close = UIButton(type: .system)
    close.setTitle("close", for: .normal)
    close.accessibilityIdentifier = "hk_layer_close"
    close.backgroundColor = .systemBackground
    close.addAction(UIAction { [weak self] _ in self?.close(byEscape: false) }, for: .primaryActionTriggered)
    close.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(close)
    NSLayoutConstraint.activate([
      card.centerXAnchor.constraint(equalTo: view.centerXAnchor),
      card.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -160),
      card.widthAnchor.constraint(equalToConstant: 240),
      card.heightAnchor.constraint(equalToConstant: 80),
      close.centerXAnchor.constraint(equalTo: view.centerXAnchor),
      close.topAnchor.constraint(equalTo: card.bottomAnchor, constant: 8),
    ])
  }

  override func viewDidAppear(_ animated: Bool) {
    super.viewDidAppear(animated)
    becomeFirstResponder()
  }

  override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
    presses.forEach { owner?.record($0) }
    super.pressesBegan(presses, with: event)
  }

  @objc private func escapePressed() { close(byEscape: true) }

  private func close(byEscape: Bool) {
    dismiss(animated: false) { [weak self] in self?.owner?.layerClosed(byEscape: byEscape) }
  }
}
