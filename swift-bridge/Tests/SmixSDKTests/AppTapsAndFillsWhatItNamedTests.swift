// What `App.tap`, `App.fill` and `App.inputText` ask the session for, what
// they return, and what they refuse. The selector is resolved by the real
// core.

import SmixCoreFFIBindings
import XCTest
@testable import SmixSDK

private struct NotRefused: Error {}

private let unnamedFill =
    "fill: the element that matched has no identifier, and this binding names a field by its "
    + "identifier. To type where the keyboard focus is, use inputText"

final class AppTapsAndFillsWhatItNamedTests: XCTestCase {
    private let driver = LateDriver(firstVisibleRead: 1, screen: LibraryAnswer.treeWithUnnamedTerms)

    private func app(_ session: TypingSession) -> App {
        App(bundleId: "dev.smix.fixture", driver: driver, session: session)
    }

    private func refusal(_ act: () async throws -> Void) async throws -> ExpectationFailure {
        do {
            try await act()
        } catch {
            let failure = try XCTUnwrap(error as? ExpectationFailure, "\(error)")
            XCTAssertEqual(failure.code, .elementNotFound)
            return failure
        }
        throw NotRefused()
    }

    func testFillTapsTheFieldFillsItAndReturnsTheReading() async throws {
        let session = TypingSession()
        let read = try await app(session).fill(.label("Email"), "hello", timeout: .zero)
        XCTAssertEqual(read, TypingSession.matched)
        XCTAssertEqual(session.taps, ["email_field"])
        XCTAssertEqual(
            session.fills, [.init(text: "hello", reads: nil, secret: false, tappedId: "email_field")])
        XCTAssertEqual(session.inputs, [])
    }

    func testFillReturnsAReadingThatCouldNotBeJudged() async throws {
        let unread = TypedRead(
            readOutcome: "unread", why: "the field has no value the runner can read",
            beforeChars: nil, afterChars: nil, masked: nil, warning: nil, focusJudged: "in",
            clearedBy: "select-delete")
        let read = try await app(TypingSession(reading: .success(unread)))
            .fill(.label("Email"), "hello", timeout: .zero)
        XCTAssertEqual(read, unread)
    }

    func testFillForwardsExpectedReadingAndSecret() async throws {
        let session = TypingSession()
        try await app(session).fill(.label("Email"), "hello", timeout: .zero, reads: "HELLO", secret: true)
        XCTAssertEqual(
            session.fills, [.init(text: "hello", reads: "HELLO", secret: true, tappedId: "email_field")])
    }

    func testFillThrowsWhatTheSessionThrows() async throws {
        let refusals = [
            ("The field read HELLO after typing.", "ASSERTION_FAILED", "app"),
            ("Keyboard focus is outside the tapped element.", "ELEMENT_NOT_FOUND", "flow"),
        ]
        for (sentence, expected, whose) in refusals {
            let session = TypingSession(reading: .failure(.Transport(
                detail: sentence, code: expected, whose: whose, hint: nil)))
            do {
                try await app(session).fill(.label("Email"), "hello", timeout: .zero)
                XCTFail("fill should throw \(expected)")
            } catch DriveError.Transport(let detail, let code, _, _) {
                XCTAssertEqual(detail, sentence)
                XCTAssertEqual(code, expected)
            }
        }
    }

    func testFillRefusesTheFocusedSelectorBeforeAnyRequest() async throws {
        let session = TypingSession()
        let app = app(session)
        let refused = try await refusal { try await app.fill(.focused, "hello", timeout: .zero) }
        XCTAssertEqual(
            refused.message, "fill names a field. To type where the keyboard focus is, use inputText")
        XCTAssertEqual(refused.selector, .focused)
        XCTAssertEqual(driver.reads, 0)
        XCTAssertEqual(session.taps, [])
        XCTAssertEqual(session.fills, [])
    }

    func testFillRefusesAnElementWithoutAnIdentifierBeforeTheTap() async throws {
        let session = TypingSession()
        let app = app(session)
        let refused = try await refusal { try await app.fill(.label("Terms"), "hello", timeout: .zero) }
        XCTAssertEqual(refused.message, unnamedFill)
        XCTAssertEqual(refused.selector, .label("Terms"))
        XCTAssertEqual(session.taps, [])
        XCTAssertEqual(session.fills, [])
    }

    func testFillFillsNothingWhenTheRunnerDidNotTapTheElement() async throws {
        let session = TypingSession(tapped: false)
        let app = app(session)
        let refused = try await refusal { try await app.fill(.label("Email"), "hello", timeout: .zero) }
        XCTAssertEqual(
            refused.message,
            #"fill: {"label":"Email"} was found in the tree and the runner did not find it in its last look, also when its time past the timeout ran out after that look; nothing was typed"#)
        XCTAssertEqual(refused.selector, .label("Email"))
        XCTAssertEqual(session.taps, ["email_field"])
        XCTAssertEqual(session.fills, [])
    }

    func testASecretFillLeavesTheSelectorOutOfItsMessage() async throws {
        let app = app(TypingSession(tapped: false))
        let refused = try await refusal {
            try await app.fill(.label("Email"), "hello", timeout: .zero, secret: true)
        }
        XCTAssertEqual(
            refused.message,
            "fill: the element was found in the tree and the runner did not find it in its last look, also when its time past the timeout ran out after that look; nothing was typed")
    }

    func testASelectorIsEncodedInOneOrderWithItsSlashesPlain() async throws {
        let encoded = try await app(TypingSession()).encodeSelector(.role(.button, name: "a/b"))
        XCTAssertEqual(encoded, #"{"name":"a/b","role":"button"}"#)
    }

    func testTapRefusesAnElementWithoutAnIdentifierBeforeTheTap() async throws {
        let session = TypingSession()
        let app = app(session)
        let refused = try await refusal { try await app.tap(.label("Terms"), timeout: .zero) }
        XCTAssertEqual(
            refused.message,
            "tap: the element that matched has no identifier, and this binding taps by identifier")
        XCTAssertEqual(refused.selector, .label("Terms"))
        XCTAssertEqual(session.taps, [])
    }

    func testTapThrowsWhenTheRunnerDidNotTapTheElement() async throws {
        let session = TypingSession(tapped: false)
        let app = app(session)
        let refused = try await refusal { try await app.tap(.label("Submit"), timeout: .zero) }
        XCTAssertEqual(
            refused.message,
            #"tap: {"label":"Submit"} was found in the tree and the runner did not find it in its last look, also when its time past the timeout ran out after that look"#)
        XCTAssertEqual(refused.selector, .label("Submit"))
        XCTAssertEqual(session.taps, ["submit_button"])
    }

    func testATapOnAnElementSeenAndNotHittableIsNotVisible() async throws {
        let sentence = #"tap_by_id: saw id="submit_button", not hittable after 5012 ms"#
        let seen = DriveError.Transport(detail: sentence, code: "NOT_VISIBLE", whose: "app", hint: "wait")
        for act in [
            { (app: App) in try await app.tap(.label("Submit"), timeout: .zero) },
            { (app: App) in _ = try await app.fill(.label("Email"), "hello", timeout: .zero) },
        ] {
            let session = TypingSession(tapThrows: seen)
            do {
                try await act(app(session))
                XCTFail("not refused")
            } catch let failure as ExpectationFailure {
                XCTAssertEqual(failure.code, .notVisible)
                XCTAssertEqual(failure.message, sentence)
                XCTAssertEqual(failure.suggestions, ["wait"])
                XCTAssertNotNil(failure.selector)
            }
            XCTAssertEqual(session.fills, [])
        }
    }

    func testATapWhoseTimeRanOutBeforeAnyLookWasReadIsNotRead() async throws {
        let sentence =
            #"tap_by_id: could not tell whether id="submit_button" is there, nothing pressed: the time past the bound ran out after 19100 ms before a look was read"#
        let unread = DriveError.Transport(detail: sentence, code: "SCREEN_NOT_READ", whose: "app", hint: "longer")
        for act in [
            { (app: App) in try await app.tap(.label("Submit"), timeout: .zero) },
            { (app: App) in _ = try await app.fill(.label("Email"), "hello", timeout: .zero) },
        ] {
            let session = TypingSession(tapThrows: unread)
            do {
                try await act(app(session))
                XCTFail("not refused")
            } catch let failure as ExpectationFailure {
                XCTAssertEqual(failure.code, .screenNotRead)
                XCTAssertEqual(failure.message, sentence)
                XCTAssertEqual(failure.suggestions, ["longer"])
            }
            XCTAssertEqual(session.fills, [])
        }
    }

    func testATapThatFailsAnotherWayThrowsWhatTheSessionThrows() async throws {
        let session = TypingSession(
            tapThrows: .Transport(detail: "gone", code: "DRIVER_ERROR", whose: "smix", hint: nil))
        do {
            try await app(session).tap(.label("Submit"), timeout: .zero)
            XCTFail("not refused")
        } catch DriveError.Transport(_, let code, _, _) {
            XCTAssertEqual(code, "DRIVER_ERROR")
        }
    }

    func testInputTextNamesNoElementAndReturnsTheReading() async throws {
        let session = TypingSession()
        let app = app(session)
        let read = try await app.inputText("-more")
        XCTAssertEqual(read, TypingSession.matched)
        try await app.inputText("-more", reads: "HELD-MORE", secret: true)
        XCTAssertEqual(session.inputs, [
            .init(text: "-more", reads: nil, secret: false, tappedId: nil),
            .init(text: "-more", reads: "HELD-MORE", secret: true, tappedId: nil),
        ])
        XCTAssertEqual(session.taps, [])
        XCTAssertEqual(session.fills, [])
    }
}
