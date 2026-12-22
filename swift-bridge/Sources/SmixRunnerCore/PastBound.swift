import Foundation

/// How long past its bound a `/tap-by-id` may go on before it presses.
///
/// Every look, every try, every scroll step and the reads before the press
/// ask XCUITest, and on a loaded machine each can take a second or more, so
/// counted from the code the work past the bound has no small upper end. It
/// is cut here instead: the time left is read between every two asks and
/// once more directly before the press, and past it nothing is pressed. The
/// layout read before the press is one run of four asks the time is not
/// read inside: the app's frame, its interface orientation, the device's
/// orientation and the screens; `smixLayout(of:)` serves every touch route,
/// so the time is read before and after it. The
/// press itself, one call to the XCTest daemon, has no limit this side can
/// read; once it is sent nothing is cut and the answer is always sent. The
/// host's `IOS_TAP_BY_ID_PAST_BOUND_MS` is this number, and its wait keeps
/// room for the press beyond it (`IOS_TAP_BY_ID_PRESS_ROOM_MS`).
public struct PastBound {
  /// The looks, the swipes into view and their settle, as the host counts
  /// them: 3 * 1072 + 2 * 100 + 8682 + 2000.
  public static let pastBoundMs: Int = 14098

  public let ends: Date
  private let now: () -> Date

  public init(
    start: Date, boundMs: Int, pastBoundMs: Int = PastBound.pastBoundMs,
    now: @escaping () -> Date
  ) {
    ends = start.addingTimeInterval(Double(boundMs + pastBoundMs) / 1000)
    self.now = now
  }

  /// Whether the time past the bound is used up: nothing more is asked or
  /// pressed.
  public var ranOut: Bool { now() >= ends }
}
