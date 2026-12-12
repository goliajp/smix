// `App.tap` and `App.fill` look for their target until the timeout they are
// given is over. The FFI handles are fakes with no Rust object behind them;
// the selector is resolved by the real core.

import Foundation
import SmixCoreFFIBindings
import XCTest
@testable import SmixSDK

/// A screen that shows `late` from the third time it is read.
private final class LateDriver: SmixDriver, @unchecked Sendable {
    private(set) var reads = 0

    init() { super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("a fake has no handle") }

    override func tree(cancel: CancelToken?) async throws -> String {
        reads += 1
        let bounds = Rect(x: 0, y: 0, w: 10, h: 10)
        let late = A11yNode(
            rawType: "button", identifier: "late", bounds: bounds, enabled: true, visible: true)
        let root = A11yNode(
            rawType: "other", bounds: bounds, enabled: true, visible: true,
            children: reads < 3 ? [] : [late])
        return String(decoding: try JSONEncoder().encode(root), as: UTF8.self)
    }
}

private final class CountingSession: SmixSession, @unchecked Sendable {
    private(set) var taps: [String] = []
    private(set) var typed: [String] = []

    init() { super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("a fake has no handle") }

    override func tapById(id: String, cancel: CancelToken?) async throws -> Bool {
        taps.append(id)
        return true
    }

    override func inputText(text: String, cancel: CancelToken?) async throws {
        typed.append(text)
    }
}

final class AppLooksAsLongAsItIsToldTests: XCTestCase {
    private let driver = LateDriver()
    private let session = CountingSession()
    private lazy var app = App(bundleId: "dev.smix.fixture", driver: driver, session: session)

    private func assertNotFound(_ act: () async throws -> Void) async {
        do {
            try await act()
            XCTFail("a target that is not there is a failure")
        } catch {
            XCTAssertEqual((error as? ExpectationFailure)?.code, .elementNotFound, "\(error)")
        }
    }

    func testTapWithZeroLooksOnceAndTapsNothing() async {
        let app = app
        await assertNotFound { try await app.tap(.id("late"), timeout: .zero) }
        XCTAssertEqual(driver.reads, 1)
        XCTAssertEqual(session.taps, [])
    }

    func testTapWaitsForATargetThatComesLate() async throws {
        try await app.tap(.id("late"), timeout: .seconds(2))
        XCTAssertEqual(driver.reads, 3)
        XCTAssertEqual(session.taps, ["late"])
    }

    func testFillWithZeroLooksOnceAndTypesNothing() async {
        let app = app
        await assertNotFound { try await app.fill(.id("late"), "hello", timeout: .zero) }
        XCTAssertEqual(driver.reads, 1)
        XCTAssertEqual(session.taps, [])
        XCTAssertEqual(session.typed, [])
    }

    func testFillWaitsForAFieldThatComesLate() async throws {
        try await app.fill(.id("late"), "hello", timeout: .seconds(2))
        XCTAssertEqual(driver.reads, 3)
        XCTAssertEqual(session.taps, ["late"])
        XCTAssertEqual(session.typed, ["hello"])
    }
}
