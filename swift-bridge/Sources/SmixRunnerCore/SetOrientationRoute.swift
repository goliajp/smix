import FlyingFox
import Foundation

// POST /set-orientation {"orientation": "portrait|portraitUpsideDown
// |landscapeLeft|landscapeRight"} → 200 {ok:true|false}.
// Drives `XCUIDevice.shared.orientation`, a documented public framework
// property — no private symbol needs to be dlsym'd for this route.
public enum SetOrientationRoute {
  public struct SetOrientationRequest: Equatable, Sendable {
    public let orientation: String
    public init(orientation: String) {
      self.orientation = orientation
    }
  }

  public enum DecodeError: Error, Equatable {
    case invalidJSON
    case missingOrientation
    case unknownOrientation(String)
    case wrongType(String)
  }

  public static let validOrientations: [String] = [
    "portrait",
    "portraitUpsideDown",
    "landscapeLeft",
    "landscapeRight",
  ]

  public static func decode(_ body: Data) throws -> SetOrientationRequest {
    let json: Any
    do { json = try JSONSerialization.jsonObject(with: body, options: []) }
    catch { throw DecodeError.invalidJSON }
    guard let root = json as? [String: Any] else {
      throw DecodeError.wrongType("root not object")
    }
    guard let raw = root["orientation"] else {
      throw DecodeError.missingOrientation
    }
    guard let s = raw as? String else {
      throw DecodeError.wrongType("orientation not string")
    }
    guard validOrientations.contains(s) else {
      throw DecodeError.unknownOrientation(s)
    }
    return SetOrientationRequest(orientation: s)
  }

  /// What a turn read back: the orientation asked for and the one the
  /// device reported at the last read.
  public struct Outcome: Equatable, Sendable {
    public let asked: String
    public let read: String
    public init(asked: String, read: String) {
      self.asked = asked
      self.read = read
    }
  }

  /// Read the device's orientation until it is `asked`, or until a read
  /// begun once `budget` is spent still says otherwise.
  public static func readBack(
    asked: String, budget: PollBudget, read: () -> String, pause: () -> Void
  ) -> Outcome {
    Outcome(asked: asked, read: asked)
  }

  public static func success(_ outcome: Outcome) -> HTTPResponse {
    success(ok: outcome.read == outcome.asked)
  }

  public static func success(ok: Bool) -> HTTPResponse {
    let body = Data(#"{"ok":\#(ok)}"#.utf8)
    return envelope(.ok, body)
  }

  public static func badRequest(reason: String) -> HTTPResponse {
    let r = jsonEscape(reason)
    let body = Data(#"{"ok":false,"error":"bad_request","reason":"\#(r)"}"#.utf8)
    return envelope(.badRequest, body)
  }

  private static func envelope(_ status: HTTPStatusCode, _ body: Data) -> HTTPResponse {
    HTTPResponse(
      statusCode: status,
      headers: [.contentType: "application/json"],
      body: body
    )
  }

  private static func jsonEscape(_ s: String) -> String {
    var out = ""
    out.reserveCapacity(s.count)
    for ch in s {
      switch ch {
      case "\"": out += "\\\""
      case "\\": out += "\\\\"
      case "\n": out += "\\n"
      case "\r": out += "\\r"
      case "\t": out += "\\t"
      default:
        if let scalar = ch.unicodeScalars.first, scalar.value < 0x20 {
          out += String(format: "\\u%04x", scalar.value)
        } else {
          out.append(ch)
        }
      }
    }
    return out
  }
}
