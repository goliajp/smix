// What `App.fill` does when the identifier of what it matched is another
// element's too. The selector is resolved, and the elements counted, by the
// real library.

import SmixCoreFFIBindings
import XCTest
@testable import SmixSDK

private func element(
    _ role: String, _ identifier: String, _ label: String, _ children: [[String: Any]] = []
) -> [String: Any] {
    var node: [String: Any] = [
        "rawType": role, "role": role, "enabled": true, "selected": false, "hasFocus": false,
        "visible": true, "bounds": ["x": 20, "y": 100, "w": 200, "h": 40], "children": children,
    ]
    if !identifier.isEmpty { node["identifier"] = identifier }
    if !label.isEmpty { node["label"] = label }
    return node
}

final class AFillOfANameAnotherElementCarriesTests: XCTestCase {
    private let session = TypingSession()

    private func screen(_ children: [[String: Any]]) -> (App, LateDriver) {
        let driver = LateDriver(firstVisibleRead: 1) {
            var root = element("other", "", "", children)
            root["role"] = nil
            root["bounds"] = ["x": 0, "y": 0, "w": 390, "h": 844]
            return String(decoding: try JSONSerialization.data(withJSONObject: root), as: UTF8.self)
        }
        return (App(bundleId: "dev.smix.fixture", driver: driver, session: session), driver)
    }

    /// A frame "a" beside its nameless input, and another row whose input is "a".
    private let twoRows = [
        element("image", "a", "Pears"), element("textField", "", ""),
        element("textField", "a", "Apples"),
    ]
    private let captionThenField = [
        element("staticText", "a", "Email"), element("textField", "a", ""),
    ]

    private func assertRefused(
        _ children: [[String: Any]], _ selector: SmixSDK.Selector, timeout: Duration = .zero,
        secret: Bool = false, line: UInt = #line
    ) async -> String {
        let (app, driver) = screen(children)
        var detail = ""
        do {
            try await app.fill(selector, "hello", timeout: timeout, secret: secret)
            XCTFail("nothing was refused", line: line)
        } catch DriveError.Transport(let said, let code, let whose, let hint) {
            detail = said
            XCTAssertEqual(code, "ELEMENT_NOT_FOUND", line: line)
            XCTAssertEqual(whose, "flow", line: line)
            XCTAssertEqual(
                hint,
                "give the text field an identifier that no other element carries, and fill by that "
                    + "identifier",
                line: line)
        } catch {
            XCTFail("\(error)", line: line)
        }
        XCTAssertEqual(driver.reads, 1, line: line)
        XCTAssertEqual(session.taps, [], line: line)
        XCTAssertEqual(session.fills, [], line: line)
        return detail
    }

    func testAFrameThatHasAnotherRowsIdentifierIsNotTapped() async {
        let said = await assertRefused(twoRows, .label("Pears"))
        XCTAssertTrue(
            said.contains(
                #"matched an element smix does not read as a text field, and another element carries its identifier "a" too. "#
                    + "This SDK taps and names a field by its identifier alone, so the text could go to "
                    + "another field. Nothing was tapped or typed"),
            said)
        XCTAssertTrue(said.contains("Apples"), said)
    }

    func testTheRefusalDoesNotWaitForTheTimeout() async {
        _ = await assertRefused(twoRows, .label("Pears"), timeout: .seconds(30))
    }

    func testASecretFillIsRefusedWithoutItsSelectorOrTheScreen() async {
        let said = await assertRefused(twoRows, .label("Pears"), secret: true)
        XCTAssertTrue(said.contains("fill: the selector matched an element smix does not read as a text field"), said)
        XCTAssertFalse(said.contains("Pears"), said)
        XCTAssertFalse(said.contains("Apples"), said)
    }

    func testAFrameWhoseOwnInputHasItsIdentifierIsNotTapped() async {
        _ = await assertRefused(
            [element("image", "a", "Pears"), element("textField", "a", "")], .label("Pears"))
    }

    func testACaptionBesideItsFieldIsNotTappedByItsWordsOrItsIndex() async {
        _ = await assertRefused(captionThenField, .label("Email"))
        _ = await assertRefused(captionThenField, .id("a").nth(0))
        _ = await assertRefused(
            [element("staticText", "a", "Email"), element("cell", "a", "", [element("textField", "", "")])],
            .label("Email"))
    }

    func testTwoElementsThatAreNoFieldsAreNotTappedByTheirIdentifier() async {
        _ = await assertRefused(
            [element("staticText", "a", "City"), element("cell", "a", "")], .id("a"))
    }

    func testAButtonWithTheFieldsIdentifierIsNotPressed() async {
        let said = await assertRefused(
            [element("textField", "a", "Name"), element("button", "a", "Clear")], .id("a"))
        XCTAssertTrue(
            said.contains(#"matched a button, and another element carries the button's identifier "a" too"#), said)
    }

    func testAnUnreadableTreeIsToldAsForATap() async throws {
        let driver = LateDriver(firstVisibleRead: 1) { "not json" }
        let app = App(bundleId: "dev.smix.fixture", driver: driver, session: session)
        var told: [String] = []
        for act in [
            { _ = try await app.tap(.id("a"), timeout: .zero) },
            { _ = try await app.fill(.id("a"), "hello", timeout: .zero) },
        ] as [() async throws -> Void] {
            do {
                try await act()
            } catch let failure as ExpectationFailure {
                XCTAssertEqual(failure.code, .driverError)
                told.append(failure.message)
            }
        }
        XCTAssertEqual(told.count, 2)
        XCTAssertTrue(told[0].hasPrefix("FFI resolveSelector raised: "), told[0])
        XCTAssertEqual(told.first, told.last)
    }

    func testAnIdentifierThatMatchesItsFieldTooIsFilledAsBefore() async throws {
        let (app, driver) = screen(captionThenField)
        let read = try await app.fill(.id("a"), "hello", timeout: .zero)
        XCTAssertEqual(read, TypingSession.matched)
        XCTAssertEqual(driver.reads, 1)
        XCTAssertEqual(session.taps, ["a"])
        XCTAssertEqual(session.fills, [.init(text: "hello", reads: nil, secret: false, tappedId: "a")])
    }
}
