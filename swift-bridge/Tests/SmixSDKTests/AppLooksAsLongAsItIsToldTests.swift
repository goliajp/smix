// `App.tap` and `App.fill` look for their target until the timeout they are
// given is over. The FFI handles are fakes with no Rust object behind them;
// the selector is resolved by the real core.

import Foundation
import SmixCoreFFIBindings
import XCTest
@testable import SmixSDK

/// A screen that shows the recorded tree from its `firstVisibleRead`th look.
final class LateDriver: SmixDriver, @unchecked Sendable {
    private(set) var reads = 0
    private let firstVisibleRead: Int
    private let screen: () throws -> String

    init(firstVisibleRead: Int = 3, screen: @escaping () throws -> String = LibraryAnswer.tree.json) {
        self.firstVisibleRead = firstVisibleRead
        self.screen = screen
        super.init(noHandle: NoHandle())
    }

    required init(unsafeFromHandle handle: UInt64) { fatalError("a fake has no handle") }

    override func tree(cancel: CancelToken?) async throws -> String {
        reads += 1
        return reads < firstVisibleRead ? try LibraryAnswer.emptyTree() : try screen()
    }
}

final class AppLooksAsLongAsItIsToldTests: XCTestCase {
    private let driver = LateDriver()
    private let session = TypingSession()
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
        await assertNotFound { try await app.tap(.id("email_field"), timeout: .zero) }
        XCTAssertEqual(driver.reads, 1)
        XCTAssertEqual(session.taps, [])
    }

    func testTapWaitsForATargetThatComesLate() async throws {
        try await app.tap(.id("email_field"), timeout: .seconds(2))
        XCTAssertEqual(driver.reads, 3)
        XCTAssertEqual(session.taps, ["email_field"])
    }

    func testFillWithZeroLooksOnceAndTypesNothing() async {
        let app = app
        await assertNotFound { try await app.fill(.id("email_field"), "hello", timeout: .zero) }
        XCTAssertEqual(driver.reads, 1)
        XCTAssertEqual(session.taps, [])
        XCTAssertTrue(session.fills.isEmpty)
    }

    func testFillWaitsForAFieldThatComesLate() async throws {
        try await app.fill(.id("email_field"), "hello", timeout: .seconds(2))
        XCTAssertEqual(driver.reads, 3)
        XCTAssertEqual(session.taps, ["email_field"])
        XCTAssertEqual(session.fills.map(\.text), ["hello"])
    }
}
