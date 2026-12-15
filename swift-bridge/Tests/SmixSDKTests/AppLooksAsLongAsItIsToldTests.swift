// `App.tap` and `App.fill` look for their target until the timeout they are
// given is over. The FFI handles are fakes with no Rust object behind them;
// the selector is resolved by the real core.

import Foundation
import SmixCoreFFIBindings
import XCTest
@testable import SmixSDK

private final class LateDriver: SmixDriver, @unchecked Sendable {
    private(set) var reads = 0
    private let firstVisibleRead: Int

    init(firstVisibleRead: Int = 3) {
        self.firstVisibleRead = firstVisibleRead
        super.init(noHandle: NoHandle())
    }

    required init(unsafeFromHandle handle: UInt64) { fatalError("a fake has no handle") }

    override func tree(cancel: CancelToken?) async throws -> String {
        reads += 1
        let bounds = Rect(x: 0, y: 0, w: 10, h: 10)
        let late = A11yNode(
            rawType: "textField", identifier: "late", label: "Email",
            bounds: bounds, enabled: true, visible: true)
        let root = A11yNode(
            rawType: "other", bounds: bounds, enabled: true, visible: true,
            children: reads < firstVisibleRead ? [] : [late])
        return String(decoding: try JSONEncoder().encode(root), as: UTF8.self)
    }
}

private final class CountingSession: SmixSession, @unchecked Sendable {
    struct Input {
        let text: String
        let reads: String?
        let secret: Bool
        let tappedId: String?
    }

    static let matched = TypedReadFfi(
        readOutcome: "matched", why: nil, beforeChars: 0, afterChars: 5, masked: false,
        warning: nil, focusJudged: "in")

    private(set) var taps: [String] = []
    private(set) var inputs: [Input] = []
    private let inputResult: Result<TypedReadFfi, DriveError>

    init(inputResult: Result<TypedReadFfi, DriveError> = .success(CountingSession.matched)) {
        self.inputResult = inputResult
        super.init(noHandle: NoHandle())
    }

    required init(unsafeFromHandle handle: UInt64) { fatalError("a fake has no handle") }

    override func tapById(id: String, cancel: CancelToken?) async throws -> Bool {
        taps.append(id)
        return true
    }

    override func inputText(
        text: String, reads: String?, secret: Bool, tappedId: String?, cancel: CancelToken?
    ) async throws -> TypedReadFfi {
        inputs.append(Input(text: text, reads: reads, secret: secret, tappedId: tappedId))
        return try inputResult.get()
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
        XCTAssertTrue(session.inputs.isEmpty)
    }

    func testFillWaitsForAFieldThatComesLate() async throws {
        try await app.fill(.id("late"), "hello", timeout: .seconds(2))
        XCTAssertEqual(driver.reads, 3)
        XCTAssertEqual(session.taps, ["late"])
        XCTAssertEqual(session.inputs.map(\.text), ["hello"])
    }
}

final class AppFillTests: XCTestCase {
    private func app(using session: CountingSession) -> App {
        App(bundleId: "dev.smix.fixture", driver: LateDriver(firstVisibleRead: 1), session: session)
    }

    func testFillReturnsWhenReadingMatches() async throws {
        let session = CountingSession(inputResult: .success(CountingSession.matched))
        try await app(using: session).fill(.label("Email"), "hello", timeout: .zero)
        XCTAssertEqual(session.inputs.map(\.text), ["hello"])
    }

    func testFillReturnsWhenReadingIsUnread() async throws {
        let unread = TypedReadFfi(
            readOutcome: "unread", why: "the field has no value the runner can read",
            beforeChars: nil, afterChars: nil, masked: nil, warning: nil, focusJudged: "in")
        let session = CountingSession(inputResult: .success(unread))
        try await app(using: session).fill(.label("Email"), "hello", timeout: .zero)
        XCTAssertEqual(session.inputs.map(\.text), ["hello"])
    }

    func testFillThrowsReadingMismatchWithOriginalDetail() async throws {
        let sentence = "The field read HELLO after typing."
        let session = CountingSession(inputResult: .failure(.Transport(
            detail: sentence, code: "ASSERTION_FAILED", whose: "app", hint: nil)))
        do {
            try await app(using: session).fill(.label("Email"), "hello", timeout: .zero)
            XCTFail("fill should throw when the reading differs")
        } catch DriveError.Transport(let detail, let code, _, _) {
            XCTAssertEqual(detail, sentence)
            XCTAssertEqual(code, "ASSERTION_FAILED")
        }
    }

    func testFillForwardsExpectedReadingAndSecret() async throws {
        let session = CountingSession()
        try await app(using: session).fill(
            .label("Email"), "hello", timeout: .zero, reads: "HELLO", secret: true)
        XCTAssertEqual(session.inputs.map(\.reads), ["HELLO"])
        XCTAssertEqual(session.inputs.map(\.secret), [true])
    }

    func testFillForwardsTheNonemptyIdItTapped() async throws {
        let session = CountingSession()
        try await app(using: session).fill(.label("Email"), "hello", timeout: .zero)
        XCTAssertEqual(session.taps, ["late"])
        XCTAssertEqual(session.inputs.map(\.tappedId), session.taps.map { Optional($0) })
    }

    func testFillThrowsWhenRunnerRefusesFocusOutsideTarget() async throws {
        let session = CountingSession(inputResult: .failure(.Transport(
            detail: "Keyboard focus is outside the tapped element.", code: "ELEMENT_NOT_FOUND",
            whose: "flow", hint: nil)))
        do {
            try await app(using: session).fill(.label("Email"), "hello", timeout: .zero)
            XCTFail("fill should throw when the runner refuses to type")
        } catch DriveError.Transport(_, let code, _, _) {
            XCTAssertEqual(code, "ELEMENT_NOT_FOUND")
        }
    }
}
