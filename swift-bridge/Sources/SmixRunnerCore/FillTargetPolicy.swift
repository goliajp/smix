import Foundation

/// A fill or a clear that names a field: is it looked for, and what
/// happens when it is not there?
///
/// The runner used to look for a typable element with the named text
/// once, and when none matched it focused the first typable element on
/// screen and typed there. A caller who named one field had the text go
/// into another, and was told it succeeded. A named field that is not
/// on screen is now not found, and nothing is focused or typed.
///
/// Typing where focus already is stays what it was, and stays separate:
/// only the form that names no field (`_focused_`, or no text at all)
/// looks for nothing. The key-events mode used to look for nothing too,
/// and typed a named field's text into whatever held focus. Whether there is anything focused to type
/// into is `FillFocusPolicy`'s question, not this one's.
///
/// A named field that was found is the target of the request: keys go only
/// once the keyboard focus is seen in it (`FillSequence`), as for a field
/// the host tapped.
public enum FillTargetPolicy {
  /// The element the look for the named field activated, read just before
  /// it was: its names, its frame and the app's frame, each
  /// `[x, y, width, height]` in the app's points.
  public struct Activated: Equatable, Sendable {
    public var identifier: String
    public var label: String
    public var frame: [Double]
    public var appFrame: [Double]
    public init(identifier: String, label: String, frame: [Double], appFrame: [Double]) {
      self.identifier = identifier
      self.label = label
      self.frame = frame
      self.appFrame = appFrame
    }
  }

  /// Where the look for the named field found it.
  public enum Found: Equatable, Sendable {
    /// A typable element in the app's tree.
    case inApp(Activated)
    /// Behind a native modal, among the windows the caller asked to see
    /// through (`include=all-windows`).
    case behindAModal(Activated)
    /// A typable element matched and its snapshot could not be taken, so
    /// it was not focused: what the snapshot said.
    case notRead(String)
    /// Nowhere the caller asked to look.
    case nowhere
  }

  /// What a fill or a clear does before its keys: wait for something to
  /// hold the focus, or look for the field it names.
  public enum Form: Equatable, Sendable { case focused, named }

  /// What a fill or a clear does once the field it names was looked for.
  public enum Begun: Equatable, Sendable {
    /// It names no field: the keys go where the focus is, with this ask.
    case focused(FillSequence.Ask)
    /// The named field was found and activated: the keys go with this ask.
    case named(FillSequence.Ask)
    /// The named field is not on screen: nothing is focused or typed.
    case notFound
    /// The named field matched and could not be read, so it was not
    /// focused and nothing is typed: what the runner saw, the snapshot's
    /// error among it.
    case notRead(saw: String)
  }

  /// Whether `selectorText` names a field. The empty text and `_focused_`
  /// name none: they type where focus already is.
  public static func namesAField(_ selectorText: String) -> Bool {
    !selectorText.isEmpty && selectorText != "_focused_"
  }

  /// The form of a request by its selector text. The dispatch mode is not
  /// asked: it changes how the characters are sent, never where, so a named
  /// field is looked for in every mode.
  public static func form(_ selectorText: String) -> Form {
    namesAField(selectorText) ? .named : .focused
  }

  /// The form of the request and, for a named field, the look for it and the
  /// ask the keys go with. `look` is called only for a named field, with the
  /// selector text and the scope (`all-windows` or nil). There is no other
  /// field to fall back on.
  public static func begin(
    _ ask: FillSequence.Ask, selectorText: String, scope: String?,
    look: (_ selectorText: String, _ scope: String?) -> Found
  ) -> Begun {
    guard form(selectorText) == .named else { return .focused(ask) }
    let found = look(selectorText, scope)
    if case .notRead(let why) = found {
      return .notRead(saw: "a field named \"\(selectorText)\" was found and could not be read "
        + "(\(why)), so it was not focused and nothing was sent")
    }
    return self.ask(ask, found).map { .named($0) } ?? .notFound
  }

  /// The ask of a request whose named field was looked for; nil when it was
  /// not found or not read. A request with no `tapped` takes the element that was
  /// activated as its target, by its names and the centre of its frame, and
  /// waits for the focus in it as long as a fill waits for a focus.
  public static func ask(_ ask: FillSequence.Ask, _ found: Found) -> FillSequence.Ask? {
    let activated: Activated
    switch found {
    case .inApp(let a), .behindAModal(let a): activated = a
    case .notRead, .nowhere: return nil
    }
    guard ask.tapped == nil else { return ask }
    let f = activated.frame
    var own = ask
    own.tapped = FocusInTarget.Tapped(
      identifier: activated.identifier.isEmpty ? nil : activated.identifier,
      label: activated.label.isEmpty ? nil : activated.label,
      point: FocusInTarget.normalised([f[0] + f[2] / 2, f[1] + f[3] / 2], in: activated.appFrame))
    own.focusBound = FocusArrival.fillBudget
    return own
  }
}
