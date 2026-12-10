import XCTest

@testable import SmixRunnerCore

final class SelectorMatchTests: XCTestCase {

    func testAValueWithoutALineBreakKeepsItsFormatPredicate() {
        XCTAssertEqual(
            SelectorMatch.plan(for: .text("Sign In")),
            .format("label == %@ OR identifier == %@", ["Sign In", "Sign In"]))
        XCTAssertEqual(
            SelectorMatch.plan(for: .id("btn-login")),
            .format("identifier == %@", ["btn-login"]))
        XCTAssertEqual(
            SelectorMatch.plan(for: .label("Sign In")),
            .format("label == %@", ["Sign In"]))
    }

    func testEachLineBreakCharacterTurnsEveryFormToASnapshotComparison() {
        XCTAssertEqual(SelectorMatch.lineBreaks.count, 4)
        var compared = 0
        for scalar in SelectorMatch.lineBreaks {
            let value = "upper\(Character(scalar))lower"
            XCTAssertEqual(
                SelectorMatch.plan(for: .text(value)),
                .snapshotCompare(fields: [.label, .identifier], value: value))
            XCTAssertEqual(
                SelectorMatch.plan(for: .id(value)),
                .snapshotCompare(fields: [.identifier], value: value))
            XCTAssertEqual(
                SelectorMatch.plan(for: .label(value)),
                .snapshotCompare(fields: [.label], value: value))
            compared += 3
        }
        XCTAssertEqual(compared, 12)
    }

    func testTheLineBreaksAreTheFourNamed() {
        XCTAssertEqual(
            SelectorMatch.lineBreaks.map { $0.value },
            [0x0A, 0x0D, 0x2028, 0x2029])
    }

    func testACarriageReturnAndLineFeedPairIsALineBreak() {
        // one Character in Swift, two scalars: looked for by scalar
        XCTAssertTrue(SelectorMatch.hasLineBreak("upper\r\nlower"))
    }

    func testWhatIsNotALineBreak() {
        for value in ["", "Sign In", "a\tb", "a\\nb", "a\u{00A0}b", "a\u{000B}b", "a\u{0085}b"] {
            XCTAssertFalse(SelectorMatch.hasLineBreak(value), value.debugDescription)
        }
    }

    func testTextIsHeldAgainstLabelThenIdentifier() {
        let fields = SelectorMatch.fields(of: .text("x"))
        XCTAssertTrue(SelectorMatch.holds(fields: fields, value: "a\nb", label: { "a\nb" }, identifier: { "" }))
        XCTAssertTrue(SelectorMatch.holds(fields: fields, value: "a\nb", label: { "" }, identifier: { "a\nb" }))
        XCTAssertFalse(SelectorMatch.holds(fields: fields, value: "a\nb", label: { "a b" }, identifier: { "a" }))
    }

    func testIdAndLabelAreExactToTheirOwnAttribute() {
        let id = SelectorMatch.fields(of: .id("x"))
        XCTAssertTrue(SelectorMatch.holds(fields: id, value: "v", label: { "" }, identifier: { "v" }))
        XCTAssertFalse(SelectorMatch.holds(fields: id, value: "v", label: { "v" }, identifier: { "" }))
        let label = SelectorMatch.fields(of: .label("x"))
        XCTAssertTrue(SelectorMatch.holds(fields: label, value: "v", label: { "v" }, identifier: { "" }))
        XCTAssertFalse(SelectorMatch.holds(fields: label, value: "v", label: { "" }, identifier: { "v" }))
    }

    func testAnAttributeIsNotReadPastTheAnswer() {
        var identifierReads = 0
        let matched = SelectorMatch.holds(
            fields: SelectorMatch.fields(of: .text("x")), value: "v",
            label: { "v" }, identifier: { identifierReads += 1; return "" })
        XCTAssertTrue(matched)
        XCTAssertEqual(identifierReads, 0)
        var labelReads = 0
        _ = SelectorMatch.holds(
            fields: SelectorMatch.fields(of: .id("x")), value: "v",
            label: { labelReads += 1; return "" }, identifier: { "v" })
        XCTAssertEqual(labelReads, 0)
    }
}
