import FlyingFox
import Foundation

// POST /tap-by-id {"id":"<a11y-id>","lookBoundMs":<ms>} → 200 {ok:<bool>, …}.
//
// Dedicated XCUIElement.tap() path for accessibility-id selectors. Lets the
// SDK opt into the XCTest gesture-recognizer chain when the default
// host-HID-at-coord tap doesn't trigger SwiftUI bindings (notably .sheet /
// .alert / .confirmationDialog / .fullScreenCover dismiss buttons on
// iOS 17+). Parallel to /tap-at-norm-coord; the /tap route is unaffected.
//
// Wire shape (purposefully minimal):
//   request:  {"id": "v2-modal-sheet-dismiss-btn", "lookBoundMs": 5000}
//             lookBoundMs: how long new looks go on being made; 0 is one
//             look, absent waits 2 s for a button and 3 s for anything else
//   response: 200 {"ok": true, …}         — element tapped
//             200 {"ok": false, …}        — nothing tapped
//             with what is known of: "lookedMs", and when it had to be
//             brought onto the screen "scroll": {"rounds", "swipes", "ms"}
//             and "settleMs"; on ok:false "seen" is "nothing" when the last
//             look was read and found nothing, "not-hittable" when it found
//             the element and no touch reached it or it still moved from
//             the swipes, "stillMoving": true beside it when the last reads
//             of its place found it moving, and absent when the
//             runner did not say what the last look saw (an exception, a
//             request without lookBoundMs whose look found nothing, or a
//             failure after the element was reached); "timeRanOut": true
//             when the time past the bound (PastBound.pastBoundMs) ran out
//             before the press, "seen" then saying what the last look that
//             was read saw; "failed" when the runner itself failed:
//             "look" the looks raised, "place" the element was found and
//             where it is was not read, "press" the touch was sent and
//             did not end well, so it may have gone in
//             400 {"ok": false, "error": "bad_request", "reason": "..."}
public enum TapByIdRoute {
  public struct TapByIdRequest: Equatable, Sendable {
    public let id: String
    public let lookBoundMs: Int?
    public init(id: String, lookBoundMs: Int? = nil) {
      self.id = id
      self.lookBoundMs = lookBoundMs
    }
  }

  /// What the last look saw of an element it did not tap.
  public enum Seen: String, Equatable, Sendable {
    case nothing
    case notHittable = "not-hittable"
  }

  /// What the runner failed at: no word on whether the element is there.
  public enum Failed: String, Equatable, Sendable {
    case look
    case place
    case press
  }

  public struct Answer: Equatable, Sendable {
    public struct Scroll: Equatable, Sendable {
      public let rounds: Int
      public let swipes: Int
      public let ms: Int
      public init(rounds: Int, swipes: Int, ms: Int) {
        (self.rounds, self.swipes, self.ms) = (rounds, swipes, ms)
      }
    }
    public let ok: Bool
    public let lookedMs: Int?
    public let scroll: Scroll?
    public let settleMs: Int?
    public let seen: Seen?
    /// beside `seen: .notHittable`: the element was read still moving from
    /// the swipes when the looks ended
    public let stillMoving: Bool
    /// the time past the bound ran out and nothing was pressed
    public let timeRanOut: Bool
    public let failed: Failed?
    public init(
      ok: Bool, lookedMs: Int? = nil, scroll: Scroll? = nil, settleMs: Int? = nil, seen: Seen? = nil,
      stillMoving: Bool = false, timeRanOut: Bool = false, failed: Failed? = nil
    ) {
      (self.ok, self.lookedMs, self.scroll, self.settleMs) = (ok, lookedMs, scroll, settleMs)
      (self.seen, self.stillMoving, self.timeRanOut) = (seen, stillMoving, timeRanOut)
      self.failed = failed
    }
  }

  public enum DecodeError: Error, Equatable {
    case invalidJSON
    case missingId
    case invalidField(String, String)
  }

  public static func decode(_ body: Data) throws -> TapByIdRequest {
    let (root, id) = try named(body)
    do { return TapByIdRequest(id: id, lookBoundMs: try TargetLook.bound(root)) }
    catch let refused as TargetLook.NotABound {
      throw DecodeError.invalidField("lookBoundMs", refused.reason)
    }
  }

  /// The id alone, for a route that looks once: a bound is not its to judge.
  public static func decodeId(_ body: Data) throws -> String { try named(body).id }

  private static func named(_ body: Data) throws -> (root: [String: Any], id: String) {
    let json: Any
    do { json = try JSONSerialization.jsonObject(with: body, options: []) }
    catch { throw DecodeError.invalidJSON }
    guard let root = json as? [String: Any] else { throw DecodeError.invalidJSON }
    guard let raw = root["id"] else { throw DecodeError.missingId }
    guard let s = raw as? String else {
      throw DecodeError.invalidField("id", "\(raw)")
    }
    guard !s.isEmpty else {
      throw DecodeError.invalidField("id", "empty")
    }
    return (root, s)
  }

  public static func response(_ a: Answer) -> HTTPResponse {
    var fields = #""ok":\#(a.ok)"#
    if let ms = a.lookedMs { fields += #","lookedMs":\#(ms)"# }
    if let s = a.scroll {
      fields += #","scroll":{"rounds":\#(s.rounds),"swipes":\#(s.swipes),"ms":\#(s.ms)}"#
    }
    if let ms = a.settleMs { fields += #","settleMs":\#(ms)"# }
    if let seen = a.seen { fields += #","seen":"\#(seen.rawValue)""# }
    if a.stillMoving { fields += #","stillMoving":true"# }
    if a.timeRanOut { fields += #","timeRanOut":true"# }
    if let failed = a.failed { fields += #","failed":"\#(failed.rawValue)""# }
    return envelope(.ok, Data("{\(fields)}".utf8))
  }

  public static func badRequest(reason: String) -> HTTPResponse {
    let escaped = reason.replacingOccurrences(of: "\\", with: "\\\\")
      .replacingOccurrences(of: "\"", with: "\\\"")
    let body = Data(#"{"ok":false,"error":"bad_request","reason":"\#(escaped)"}"#.utf8)
    return envelope(.badRequest, body)
  }

  private static func envelope(_ status: HTTPStatusCode, _ body: Data) -> HTTPResponse {
    HTTPResponse(
      statusCode: status,
      headers: [.contentType: "application/json"],
      body: body
    )
  }
}
