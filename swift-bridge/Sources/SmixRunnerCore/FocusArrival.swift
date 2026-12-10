import Foundation

/// Whether keyboard focus, or the keyboard, has arrived — over a run of
/// looks, within a budget.
///
/// A touch on a field and the field holding focus are two moments. Right
/// after a cold launch they have been far enough apart that a single look
/// between them found neither focus nor a keyboard, and the step that was
/// about to type failed while the field was on its way to taking focus.
/// The same gap, one stage later, is a field that holds focus while its
/// keyboard is still on its way into the tree.
///
/// Pure: it is handed what each look saw and when the look began, so the
/// whole decision runs in a test with no device.
public enum FocusArrival {
  public struct Look: Equatable, Sendable {
    /// When the look began, in seconds since the wait began. Began, not
    /// returned: see `PollBudget`.
    public let at: TimeInterval
    public let focus: Bool
    public let keyboard: Bool
    public init(at: TimeInterval, focus: Bool, keyboard: Bool) {
      self.at = at
      self.focus = focus
      self.keyboard = keyboard
    }
  }

  public enum Awaited: Equatable, Sendable {
    /// Somewhere for typed characters to go: an element holding focus, or
    /// a keyboard (a field the tree cannot address still raises one).
    case focusOrKeyboard
    /// The keyboard of a field that already holds focus.
    case keyboard
  }

  public enum Verdict: Equatable, Sendable {
    /// The latest look saw it; `looks` is how many it took.
    case arrived(looks: Int)
    case keepLooking
    /// A look begun at or after the budget still did not see it.
    case never(saw: String)
  }

  /// How long a fill that names no field waits for focus or a keyboard:
  /// what a first keyboard after a cold start is given elsewhere.
  public static let fillBudget: TimeInterval = 2.0

  public static func verdict(
    _ looks: [Look], awaiting: Awaited, budget: TimeInterval
  ) -> Verdict {
    guard let last = looks.last else { return .keepLooking }
    let seen: Bool
    let unseen: String
    switch awaiting {
    case .focusOrKeyboard:
      seen = last.focus || last.keyboard
      unseen = "nothing took keyboard focus and no keyboard came up"
    case .keyboard:
      seen = last.keyboard
      unseen = "a field held keyboard focus and no keyboard came up"
    }
    if seen { return .arrived(looks: looks.count) }
    // only a look begun once the budget is over ends the wait: one begun
    // inside it may have read the screen before the change
    guard last.at >= budget else { return .keepLooking }
    let count = looks.count == 1 ? "1 look" : "\(looks.count) looks"
    return .never(saw: "\(unseen) in \(count) over \(String(format: "%.1f", last.at)) s")
  }
}
