// The JSON the Rust library answers, as its own tests record it. The fakes
// here hand these bytes to the SDK, so a fake cannot answer a shape the
// library does not.

import Foundation
import XCTest

enum LibraryAnswer: String {
    case tree, sessions, popups

    func json() throws -> String {
        let url = try XCTUnwrap(
            Bundle.module.url(forResource: "fixtures/ffi/\(rawValue)", withExtension: "json"),
            "the recorded \(rawValue) answer is missing from the test bundle")
        return try String(contentsOf: url, encoding: .utf8)
    }

    /// The recorded screen with the checkbox "Terms" carrying no identifier.
    static func treeWithUnnamedTerms() throws -> String {
        let named = try tree.json()
        let unnamed = named.replacingOccurrences(of: #""identifier":"terms_box","#, with: "")
        XCTAssertNotEqual(unnamed, named)
        return unnamed
    }

    /// The recorded screen before anything is on it.
    static func emptyTree() throws -> String {
        let data = Data(try tree.json().utf8)
        var answer = try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
        answer["children"] = [Any]()
        return String(decoding: try JSONSerialization.data(withJSONObject: answer), as: UTF8.self)
    }
}
