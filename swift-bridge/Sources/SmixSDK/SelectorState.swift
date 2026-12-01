// The candidate's own state as a selector narrows by it, and the index
// pick's wire form, kept beside Selector's codec.

import Foundation

extension Selector {
    /// Only a candidate that takes input (`true`) or is disabled (`false`).
    public func enabled(_ value: Bool = true) -> Selector {
        withModifiers { $0.enabled = value }
    }
    /// Only the selected one of its group (a tab, a segment), or the others.
    public func selected(_ value: Bool = true) -> Selector {
        withModifiers { $0.selected = value }
    }
    /// Only a checked switch, checkbox or radio, or what is not checked.
    public func checked(_ value: Bool = true) -> Selector {
        withModifiers { $0.checked = value }
    }
}

extension AnyKey {
    static let enabled = AnyKey(stringValue: "enabled")
    static let selected = AnyKey(stringValue: "selected")
    static let checked = AnyKey(stringValue: "checked")
}

func encodeIndex(
    _ idx: IndexModifiers,
    into container: inout KeyedEncodingContainer<AnyKey>
) throws {
    if let v = idx.nth { try container.encode(v, forKey: .nth) }
    if let v = idx.first { try container.encode(v, forKey: .first) }
    if let v = idx.last { try container.encode(v, forKey: .last) }
}

func decodeIndex(
    from container: KeyedDecodingContainer<AnyKey>
) throws -> IndexModifiers {
    IndexModifiers(
        nth: try? container.decode(Int.self, forKey: .nth),
        first: try? container.decode(Bool.self, forKey: .first),
        last: try? container.decode(Bool.self, forKey: .last)
    )
}
