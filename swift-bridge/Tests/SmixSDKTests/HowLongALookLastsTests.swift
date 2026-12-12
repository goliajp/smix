// When a look for a target ends: by when the last look began, never by
// when it answered. The FFI handles are fakes with no Rust object behind
// them; the selector is resolved by the real core.

import Foundation
import SmixCoreFFIBindings
import XCTest
@testable import SmixSDK

private struct ReadTooOften: Error {}

/// What one read of the screen answers, and how long it takes.
private struct Read {
    var takes: Duration = .zero
    var shows = false
}

/// Plays `script` one read at a time; its last entry repeats.
private final class ScriptedDriver: SmixDriver, @unchecked Sendable {
    private(set) var reads = 0
    private let script: [Read]
    private let text: String?

    init(_ script: [Read], text: String? = nil) {
        self.script = script
        self.text = text
        super.init(noHandle: NoHandle())
    }
    required init(unsafeFromHandle handle: UInt64) { fatalError("a fake has no handle") }

    override func tree(cancel: CancelToken?) async throws -> String {
        reads += 1
        // a look with no end would otherwise hang the suite
        if reads > 40 { throw ReadTooOften() }
        let read = script[min(reads, script.count) - 1]
        try await Task.sleep(for: read.takes)
        if let text { return text }
        let bounds = Rect(x: 0, y: 0, w: 10, h: 10)
        let late = A11yNode(
            rawType: "button", identifier: "late", bounds: bounds, enabled: true, visible: true)
        let root = A11yNode(
            rawType: "other", bounds: bounds, enabled: true, visible: true,
            children: read.shows ? [late] : [])
        return String(decoding: try JSONEncoder().encode(root), as: UTF8.self)
    }
}

private final class CountingSession: SmixSession, @unchecked Sendable {
    private(set) var taps: [String] = []

    init() { super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("a fake has no handle") }

    override func tapById(id: String, cancel: CancelToken?) async throws -> Bool {
        taps.append(id)
        return true
    }
}

final class HowLongALookLastsTests: XCTestCase {
    private let session = CountingSession()
    private let timeout: Duration = .milliseconds(300)
    private let slow = Read(takes: .milliseconds(400))

    private func app(_ driver: ScriptedDriver) -> App {
        App(bundleId: "dev.smix.fixture", driver: driver, session: session)
    }

    func testTapLooksAgainAfterALookThatOutlastedTheTimeout() async throws {
        let driver = ScriptedDriver([slow, Read(shows: true)])
        try await app(driver).tap(.id("late"), timeout: timeout)
        XCTAssertEqual(driver.reads, 2)
        XCTAssertEqual(session.taps, ["late"])
    }

    // a locator reads the screen once before its first look
    func testToBeVisibleLooksAgainAfterALookThatOutlastedTheTimeout() async throws {
        let driver = ScriptedDriver([Read(), slow, Read(shows: true)])
        try await app(driver).find(.id("late")).toBeVisible(timeout: timeout)
        XCTAssertEqual(driver.reads, 3)
    }

    func testToHaveCountLooksAgainAfterALookThatOutlastedTheTimeout() async throws {
        let driver = ScriptedDriver([Read(), slow, Read(shows: true)])
        try await app(driver).find(.id("late")).toHaveCount(1, timeout: timeout)
        XCTAssertEqual(driver.reads, 4)
    }

    func testTapGivesUpOnATargetThatNeverComes() async {
        let driver = ScriptedDriver([Read()])
        let app = app(driver)
        let began = ContinuousClock.now
        do {
            try await app.tap(.id("late"), timeout: timeout)
            XCTFail("a target that is not there is a failure")
        } catch {
            XCTAssertEqual((error as? ExpectationFailure)?.code, .elementNotFound, "\(error)")
        }
        let took = began.duration(to: .now)
        XCTAssertGreaterThan(driver.reads, 1)
        XCTAssertEqual(session.taps, [])
        XCTAssertLessThan(took, .seconds(3))
    }

    func testAFailureThatIsNotAMissingElementEndsTheLook() async {
        let driver = ScriptedDriver([Read()], text: "not a tree")
        let app = app(driver)
        do {
            try await app.tap(.id("late"), timeout: .seconds(2))
            XCTFail("a tree the resolver refuses is a failure")
        } catch {
            XCTAssertEqual((error as? ExpectationFailure)?.code, .driverError, "\(error)")
        }
        XCTAssertEqual(driver.reads, 1)
        XCTAssertEqual(session.taps, [])
    }
}
