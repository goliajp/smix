import Foundation

// POST /scroll-screen {"direction", "fromNx", "fromNy", "toNx", "toNy"}
// → 200 {ok:<bool>}. One step of a bare scroll: `direction` is which way to
// look for content, and the four numbers are the finger path that brings it
// into view, as shares of the screen.
//
// A device with a touch screen makes that path through the handler
// `/swipe-at-norm-coord` uses, so the two routes cannot make different
// gestures of the same numbers. An Apple TV has no finger and scrolls with
// the remote: the arrow toward where the scroll looks, pressed by the
// handler `/swipe-once` uses there.
//
// The body is read by the two routes it is made of, so a bad direction or a
// missing coordinate is refused under the name those routes give it.
public enum ScrollScreenRoute {
  public struct ScrollScreenRequest: Equatable, Sendable {
    public let direction: SwipeOnceRoute.Direction
    public let path: SwipeAtCoordRoute.SwipeAtCoordRequest
    public init(direction: SwipeOnceRoute.Direction, path: SwipeAtCoordRoute.SwipeAtCoordRequest) {
      self.direction = direction
      self.path = path
    }
  }

  public static func decode(_ body: Data) throws -> ScrollScreenRequest {
    ScrollScreenRequest(
      direction: try SwipeOnceRoute.decode(body).direction,
      path: try SwipeAtCoordRoute.decode(body))
  }

  /// What one step is on this device.
  public enum Act: Equatable, Sendable {
    /// One finger along the path the request carries.
    case swipe(SwipeAtCoordRoute.SwipeAtCoordRequest)
    /// The remote's arrow toward where the scroll looks.
    case remoteArrow(SwipeOnceRoute.Direction)
  }

  public static func act(_ req: ScrollScreenRequest, noTouchScreen: Bool) -> Act {
    noTouchScreen ? .remoteArrow(req.direction) : .swipe(req.path)
  }
}
