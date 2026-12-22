// Every JSON string the SDK takes from the library, read in the shape the
// library answers it. The FFI handles are fakes with no Rust object behind
// them; the selector is resolved by the real core.

import SmixCoreFFIBindings
import XCTest
@testable import SmixSDK

private final class RecordedDriver: SmixDriver, @unchecked Sendable {
    private let session: SmixSession

    init(_ session: SmixSession) {
        self.session = session
        super.init(noHandle: NoHandle())
    }
    required init(unsafeFromHandle handle: UInt64) { fatalError("a fake has no handle") }

    override func tree(cancel: CancelToken?) async throws -> String { try LibraryAnswer.tree.json() }
    override func listSessions(cancel: CancelToken?) async throws -> String { try LibraryAnswer.sessions.json() }
    override func openSession(bundleId: String, cancel: CancelToken?) async throws -> SmixSession { session }
}

private final class RecordedSession: SmixSession, @unchecked Sendable {
    private(set) var taps: [String] = []
    private(set) var typed: [String] = []
    private let token: String

    init(id token: String = "s-1") {
        self.token = token
        super.init(noHandle: NoHandle())
    }
    required init(unsafeFromHandle handle: UInt64) { fatalError("a fake has no handle") }

    override func id() -> String { token }
    override func tapById(id: String, lookBoundMs: UInt64, cancel: CancelToken?) async throws -> Bool {
        taps.append(id)
        return true
    }
    override func fill(
        text: String, tappedId: String, reads: String?, secret: Bool, cancel: CancelToken?
    ) async throws -> TypedReadFfi {
        typed.append(text)
        return TypedReadFfi(
            readOutcome: "matched", why: nil, beforeChars: 0, afterChars: 5, masked: false,
            warning: nil, focusJudged: "in", clearedBy: nil)
    }
    override func systemPopups(cancel: CancelToken?) async throws -> String { try LibraryAnswer.popups.json() }
}

final class TheSdkReadsWhatTheLibraryAnswersTests: XCTestCase {
    private let session = RecordedSession()
    private lazy var driver = RecordedDriver(session)
    private lazy var app = App(bundleId: "com.example.app", driver: driver, session: session)

    func testTreeIsTheRootOfTheScreen() async throws {
        let tree = try await app.tree()
        XCTAssertEqual(tree.rawType, "android.view.WindowRoot")
        XCTAssertEqual(tree.findById("email_field")?.role, .textField)
        XCTAssertEqual(tree.flatten().count, 5)
    }

    func testTapNamesANodeOfTheTree() async throws {
        try await app.tap(.label("Submit"), timeout: .zero)
        XCTAssertEqual(session.taps, ["submit_button"])
    }

    func testFillNamesANodeOfTheTree() async throws {
        try await app.fill(.id("email_field"), "hello", timeout: .zero)
        XCTAssertEqual(session.taps, ["email_field"])
        XCTAssertEqual(session.typed, ["hello"])
    }

    func testFindReadsTheTree() async throws {
        let button = await app.find(.id("submit_button"))
        try await button.toBeVisible(timeout: .zero)
        try await button.toHaveLabel("Submit", timeout: .zero)
        try await button.toHaveCount(1, timeout: .zero)
    }

    /// The SDK's node type has no `checked`: only the library's own string
    /// says it.
    func testFindResolvesInTheTreeAsTheLibraryAnsweredIt() async throws {
        let box = await app.find(.id("terms_box").checked())
        try await box.toBeVisible(timeout: .zero)
        try await box.toHaveCount(1, timeout: .zero)
        let labels = try await app.matchLabels(for: .id("terms_box").checked())
        XCTAssertEqual(labels, ["Terms"])
    }

    func testAMissListsWhatIsOnTheScreen() async {
        let app = app
        do {
            try await app.tap(.id("not_there"), timeout: .zero)
            XCTFail("a target that is not there is a failure")
        } catch {
            let failure = error as? ExpectationFailure
            XCTAssertEqual(failure?.code, .elementNotFound, "\(error)")
            XCTAssertEqual(failure?.visibleElements.count, 5)
        }
    }

    func testPopupsAreRead() async throws {
        let popups = try await app.systemPopups()
        XCTAssertEqual(popups.map(\.type), ["alert"])
        XCTAssertEqual(popups.first?.buttons.map(\.id), ["allow", "deny"])
        XCTAssertEqual(popups.first?.buttons.map(\.outcomeHint), ["grants the camera permission", nil])
    }

    func testASessionIsFoundInTheRunnersList() async throws {
        let listed = try await Session.open(driver, bundleId: "com.example.app").stillValid()
        XCTAssertTrue(listed)
        let other = RecordedDriver(RecordedSession(id: "s-2"))
        let unlisted = try await Session.open(other, bundleId: "com.example.app").stillValid()
        XCTAssertFalse(unlisted)
    }
}
