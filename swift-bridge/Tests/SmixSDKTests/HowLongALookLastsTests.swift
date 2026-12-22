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
        return read.shows ? try LibraryAnswer.tree.json() : try LibraryAnswer.emptyTree()
    }
}

final class HowLongALookLastsTests: XCTestCase {
    private let session = TypingSession()
    private let timeout: Duration = .milliseconds(300)
    private let slow = Read(takes: .milliseconds(400))

    private func app(_ driver: ScriptedDriver) -> App {
        App(bundleId: "dev.smix.fixture", driver: driver, session: session)
    }

    func testTapLooksAgainAfterALookThatOutlastedTheTimeout() async throws {
        let driver = ScriptedDriver([slow, Read(shows: true)])
        try await app(driver).tap(.id("email_field"), timeout: timeout)
        XCTAssertEqual(driver.reads, 2)
        XCTAssertEqual(session.taps, ["email_field"])
    }

    // a locator reads the screen once before its first look
    func testToBeVisibleLooksAgainAfterALookThatOutlastedTheTimeout() async throws {
        let driver = ScriptedDriver([Read(), slow, Read(shows: true)])
        try await app(driver).find(.id("email_field")).toBeVisible(timeout: timeout)
        XCTAssertEqual(driver.reads, 3)
    }

    func testToHaveCountLooksAgainAfterALookThatOutlastedTheTimeout() async throws {
        let driver = ScriptedDriver([Read(), slow, Read(shows: true)])
        try await app(driver).find(.id("email_field")).toHaveCount(1, timeout: timeout)
        XCTAssertEqual(driver.reads, 4)
    }

    func testTapGivesUpOnATargetThatNeverComes() async {
        let driver = ScriptedDriver([Read()])
        let app = app(driver)
        let began = ContinuousClock.now
        do {
            try await app.tap(.id("email_field"), timeout: timeout)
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
            try await app.tap(.id("email_field"), timeout: .seconds(2))
            XCTFail("a tree the resolver refuses is a failure")
        } catch {
            XCTAssertEqual((error as? ExpectationFailure)?.code, .driverError, "\(error)")
        }
        XCTAssertEqual(driver.reads, 1)
        XCTAssertEqual(session.taps, [])
    }

    // the runner is told what is left of the timeout after the tree look

    private typealias Act = (App) async throws -> Void
    private static let tap: Act = { try await $0.tap(.id("email_field"), timeout: .milliseconds(2000)) }
    private static let fill: Act = {
        try await $0.fill(.id("email_field"), "hello", timeout: .milliseconds(2000))
    }

    private func boundGiven(_ act: Act, readTaking takes: Duration) async throws -> UInt64 {
        try await act(app(ScriptedDriver([Read(takes: takes, shows: true)])))
        XCTAssertEqual(session.taps, ["email_field"])
        return try XCTUnwrap(session.bounds.first)
    }

    // of 2000 ms a look of 1200 leaves 800 at most, and no less than the whole act left:
    // a slow machine takes longer over both
    private func assertWhatIsLeftIsGiven(_ act: Act, line: UInt = #line) async throws {
        let began = ContinuousClock.now
        let bound = try await boundGiven(act, readTaking: .milliseconds(1200))
        let took = began.duration(to: .now) / .milliseconds(1)
        XCTAssertLessThanOrEqual(bound, 800, line: line)
        XCTAssertGreaterThanOrEqual(Double(bound), (2000 - took).rounded(.down), "the act took \(took) ms", line: line)
        XCTAssertGreaterThan(bound, 0, "the act took \(took) ms", line: line)
    }

    func testTapGivesTheRunnerWhatIsLeftAfterTheTreeLook() async throws {
        try await assertWhatIsLeftIsGiven(Self.tap)
    }

    func testFillGivesTheRunnerWhatIsLeftAfterTheTreeLook() async throws {
        try await assertWhatIsLeftIsGiven(Self.fill)
    }

    func testTapAfterATreeLookThatTookTheWholeTimeoutGivesZero() async throws {
        let bound = try await boundGiven(Self.tap, readTaking: .milliseconds(2000))
        XCTAssertEqual(bound, 0)
    }

    func testFillAfterATreeLookThatTookTheWholeTimeoutGivesZero() async throws {
        let bound = try await boundGiven(Self.fill, readTaking: .milliseconds(2000))
        XCTAssertEqual(bound, 0)
    }

    func testTapWithZeroGivesZero() async throws {
        let bound = try await boundGiven({ try await $0.tap(.id("email_field"), timeout: .zero) }, readTaking: .zero)
        XCTAssertEqual(bound, 0)
    }

    func testFillWithZeroGivesZero() async throws {
        let bound = try await boundGiven(
            { try await $0.fill(.id("email_field"), "hello", timeout: .zero) }, readTaking: .zero)
        XCTAssertEqual(bound, 0)
    }

    func testTapWithNoTimeoutGivesWhatIsLeftOfTheUsualLook() async throws {
        let bound = try await boundGiven({ try await $0.tap(.id("email_field")) }, readTaking: .zero)
        XCTAssert((1...UInt64(TargetLook.usualMs)).contains(bound), "\(bound)")
    }

    func testFillWithNoTimeoutGivesWhatIsLeftOfTheUsualLook() async throws {
        let bound = try await boundGiven({ try await $0.fill(.id("email_field"), "hello") }, readTaking: .zero)
        XCTAssert((1...UInt64(TargetLook.usualMs)).contains(bound), "\(bound)")
    }

    func testTapWithAHugeTimeoutGivesTheLongestLookTheRunnerTakes() async throws {
        let bound = try await boundGiven(
            { try await $0.tap(.id("email_field"), timeout: .seconds(Int64.max)) }, readTaking: .zero)
        XCTAssertEqual(bound, TargetLook.tapByIdBoundMaxMs)
    }

    func testTapWithATimeoutPastWhatTheRunnerTakesGivesTheLongestLook() async throws {
        let bound = try await boundGiven(
            { try await $0.tap(.id("email_field"), timeout: .seconds(600)) }, readTaking: .zero)
        XCTAssertEqual(bound, TargetLook.tapByIdBoundMaxMs)
    }

    func testFillWithAHugeTimeoutGivesTheLongestLookTheRunnerTakes() async throws {
        let bound = try await boundGiven(
            { try await $0.fill(.id("email_field"), "hello", timeout: .seconds(Int64.max)) }, readTaking: .zero)
        XCTAssertEqual(bound, TargetLook.tapByIdBoundMaxMs)
    }
}
