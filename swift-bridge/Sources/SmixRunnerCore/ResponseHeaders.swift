// Headers a response carries besides its answer.

import FlyingFox
import Foundation

/// What each stage of one request took, sent back as `X-Smix-Stages:
/// app=2 frame=31 snapshot=88 synthesize=281` for the host's
/// `SMIX_TIMING`.
public final class RouteStages: @unchecked Sendable {
  /// The header the stages go out in.
  public static let header = "X-Smix-Stages"

  /// Said by `/health`: the simulator the runner runs in, by UDID.
  public static let deviceHeader = "X-Smix-Device"

  /// Said on every response: a touch aimed at an element is refused when
  /// the element is not where the host saw it, so a host may let that check
  /// stand in for a second reading of the tree.
  public static let aimHeader = "X-Smix-Aim"

  /// The request being served's recorder; nil outside one.
  @TaskLocal public static var current: RouteStages? = nil

  private let lock = NSLock()
  private var stages: [(String, Int)] = []

  public init() {}

  /// Run `body` as stage `name` of the current request, and time it.
  public static func time<T>(_ name: String, _ body: () throws -> T) rethrows -> T {
    let began = DispatchTime.now().uptimeNanoseconds
    defer { current?.add(name, since: began) }
    return try body()
  }

  /// [`time`] for an async stage.
  public static func time<T>(_ name: String, _ body: () async throws -> T) async rethrows -> T {
    let began = DispatchTime.now().uptimeNanoseconds
    defer { current?.add(name, since: began) }
    return try await body()
  }

  private func add(_ name: String, since began: UInt64) {
    let ms = Int((DispatchTime.now().uptimeNanoseconds - began) / 1_000_000)
    lock.lock()
    stages.append((name, ms))
    lock.unlock()
  }

  /// "app=2 frame=31" — every stage that ran, or nil when none did.
  public var value: String? {
    lock.lock()
    defer { lock.unlock() }
    return stages.isEmpty ? nil : stages.map { "\($0.0)=\($0.1)" }.joined(separator: " ")
  }
}

extension SmixRunnerServer {
  /// Return a copy of the response with an extra header injected.
  /// FlyingFox's HTTPResponse is a value type so mutating a copy is cheap.
  public static func withHeader(_ response: HTTPResponse, name: String, value: String) async -> HTTPResponse {
    var headers = response.headers
    headers[HTTPHeader(name)] = value
    let body: Data
    do {
      body = try await response.bodyData
    } catch {
      body = Data()
    }
    return HTTPResponse(
      statusCode: response.statusCode,
      headers: headers,
      body: body
    )
  }
}
