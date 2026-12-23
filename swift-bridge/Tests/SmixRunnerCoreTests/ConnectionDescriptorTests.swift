import FlyingFox
import Foundation
import XCTest

@testable import SmixRunnerCore

// The runner keeps a connection open for the next request until it reads
// end of stream, so every connection a client never ends holds one of the
// runner's descriptors. On a phone the host reaches the runner through a
// port forward; when that forward did not pass the host's close on, the
// runner held every connection it was ever sent and died on "Too many open
// files". This pins the runner's half: a client that says end of stream,
// even before closing its own socket, gets its descriptor back.
final class ConnectionDescriptorTests: XCTestCase {

  private static let connections = 40

  func test_a_connection_the_client_ends_gives_its_descriptor_back() async throws {
    let server = SmixRunnerServer.makeServer(port: 0)
    await server.appendRoute("GET /health") { _ in
      HTTPResponse(statusCode: .ok, body: Data("ok".utf8))
    }
    let runTask = Task { try await server.run() }
    defer { runTask.cancel() }
    var port: UInt16 = 0
    for _ in 0..<100 {
      if case .ip4(_, let p)? = await server.listeningAddress, p != 0 {
        port = p
        break
      }
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    XCTAssertNotEqual(port, 0, "the server did not bind")
    let bound = port

    let outcome = await offThePool { () -> (Int, Int, Int, [String]) in
      let before = Self.openDescriptors()
      var held: [Int32] = []
      var failures: [String] = []
      for _ in 0..<Self.connections {
        let fd = Self.connect(bound)
        if let failure = Self.askHealth(fd) { failures.append(failure) }
        held.append(fd)
      }
      // client and server each hold one end of every connection
      let whileOpen = Self.openDescriptors()
      for fd in held {
        shutdown(fd, SHUT_WR)
        if let failure = Self.readUntilEndOfStream(fd) { failures.append(failure) }
        close(fd)
      }
      return (before, whileOpen, Self.openDescriptors(), failures)
    }
    let (before, whileOpen, after, failures) = outcome
    XCTAssertEqual(failures, [], "requests that did not go as a client expects")
    XCTAssertEqual(
      whileOpen - before, 2 * Self.connections,
      "descriptors the count saw for \(Self.connections) open connections (the count itself)")
    XCTAssertEqual(
      after, before,
      "descriptors still open after \(Self.connections) connections were ended by the client")
    await server.stop(timeout: 0.5)
  }

  private static func openDescriptors() -> Int {
    // the listing opens one descriptor of its own, the same every time
    (try? FileManager.default.contentsOfDirectory(atPath: "/dev/fd").count) ?? -1
  }

  private static func connect(_ port: UInt16) -> Int32 {
    let fd = socket(AF_INET, SOCK_STREAM, 0)
    var timeout = timeval(tv_sec: 5, tv_usec: 0)
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &timeout, socklen_t(MemoryLayout<timeval>.size))
    var addr = sockaddr_in()
    addr.sin_family = sa_family_t(AF_INET)
    addr.sin_port = port.bigEndian
    addr.sin_addr.s_addr = inet_addr("127.0.0.1")
    _ = withUnsafePointer(to: &addr) {
      $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
        Darwin.connect(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
      }
    }
    return fd
  }

  /// One keep-alive request, answer read, connection left open.
  private static func askHealth(_ fd: Int32) -> String? {
    let request = Array("GET /health HTTP/1.1\r\nHost: runner\r\n\r\n".utf8)
    guard write(fd, request, request.count) == request.count else { return "write failed" }
    var got: [UInt8] = []
    var buf = [UInt8](repeating: 0, count: 512)
    while !got.suffix(2).elementsEqual(Array("ok".utf8)) {
      let n = read(fd, &buf, buf.count)
      if n <= 0 { return "no answer (read \(n), errno \(errno))" }
      got.append(contentsOf: buf[0..<n])
    }
    return nil
  }

  private static func readUntilEndOfStream(_ fd: Int32) -> String? {
    var buf = [UInt8](repeating: 0, count: 64)
    let n = read(fd, &buf, buf.count)
    return n == 0 ? nil : "the server did not end the connection (read \(n), errno \(errno))"
  }

  // blocking socket calls stay off the cooperative pool the server runs on
  private func offThePool<T: Sendable>(_ body: @escaping @Sendable () -> T) async -> T {
    await withCheckedContinuation { cont in
      DispatchQueue.global().async { cont.resume(returning: body()) }
    }
  }
}
