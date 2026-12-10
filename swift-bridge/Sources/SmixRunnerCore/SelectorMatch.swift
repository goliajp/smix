// How a selector's value is held against an element, and by which reader.
//
// A query predicate written as a format string does not match a UIKit
// element whose label has a line break in it, though the snapshot the tree
// is built from carries that label with the break. So a value with a line
// break is compared against a snapshot's attributes, and every other value
// keeps the format predicate it has always had.

import Foundation

public enum SelectorMatch: Equatable, Sendable {
    /// The attributes a selector form is held against; any one matching
    /// is a match.
    public enum Field: String, Equatable, Sendable {
        case label
        case identifier
    }

    /// A format predicate and its arguments, evaluated by the query.
    case format(String, [String])
    /// An exact comparison of `value` with these attributes of a snapshot.
    case snapshotCompare(fields: [Field], value: String)

    /// The characters that end a line. One definition for every site.
    public static let lineBreaks: [Unicode.Scalar] = ["\n", "\r", "\u{2028}", "\u{2029}"]

    public static func hasLineBreak(_ value: String) -> Bool {
        value.unicodeScalars.contains { lineBreaks.contains($0) }
    }

    /// `text` is `label OR identifier`: it is what callers have been
    /// getting, and narrowing it would break flows that rely on a text
    /// selector landing on an identifier. `id` and `label` are exact.
    public static func fields(of selector: RouteSelector) -> [Field] {
        switch selector {
        case .text: return [.label, .identifier]
        case .id: return [.identifier]
        case .label: return [.label]
        }
    }

    public static func plan(for selector: RouteSelector) -> SelectorMatch {
        let fields = fields(of: selector)
        let value = selector.raw
        if hasLineBreak(value) {
            return .snapshotCompare(fields: fields, value: value)
        }
        return .format(
            fields.map { "\($0.rawValue) == %@" }.joined(separator: " OR "),
            fields.map { _ in value })
    }

    /// Whether `value` is one of the named attributes. The attributes are
    /// read only as far as the answer needs: on a live element each read
    /// is a snapshot.
    public static func holds(
        fields: [Field], value: String,
        label: () -> String, identifier: () -> String
    ) -> Bool {
        fields.contains { field in
            switch field {
            case .label: return label() == value
            case .identifier: return identifier() == value
            }
        }
    }
}
