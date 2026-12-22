// A session with no Rust object behind it: it records what the SDK asks it
// to tap and type, and answers what the test gives it.

import SmixCoreFFIBindings
@testable import SmixSDK

final class TypingSession: SmixSession, @unchecked Sendable {
    struct Typed: Equatable {
        let text: String
        let reads: String?
        let secret: Bool
        let tappedId: String?
    }

    static let matched = TypedRead(
        readOutcome: "matched", why: nil, beforeChars: 7, afterChars: 5, masked: false,
        warning: nil, focusJudged: "in", clearedBy: nil)

    private(set) var taps: [String] = []
    /// The `lookBoundMs` each tap was given, in order.
    private(set) var bounds: [UInt64] = []
    private(set) var fills: [Typed] = []
    private(set) var inputs: [Typed] = []
    private let tapped: Bool
    private let reading: Result<TypedRead, DriveError>

    private let tapThrows: DriveError?

    init(
        tapped: Bool = true, tapThrows: DriveError? = nil,
        reading: Result<TypedRead, DriveError> = .success(TypingSession.matched)
    ) {
        self.tapped = tapped
        self.tapThrows = tapThrows
        self.reading = reading
        super.init(noHandle: NoHandle())
    }

    required init(unsafeFromHandle handle: UInt64) { fatalError("a fake has no handle") }

    override func tapById(id: String, lookBoundMs: UInt64, cancel: CancelToken?) async throws -> Bool {
        taps.append(id)
        bounds.append(lookBoundMs)
        if let tapThrows { throw tapThrows }
        return tapped
    }

    override func fill(
        text: String, tappedId: String, reads: String?, secret: Bool, cancel: CancelToken?
    ) async throws -> TypedReadFfi {
        fills.append(Typed(text: text, reads: reads, secret: secret, tappedId: tappedId))
        return try reading.get()
    }

    override func inputText(
        text: String, reads: String?, secret: Bool, tappedId: String?, cancel: CancelToken?
    ) async throws -> TypedReadFfi {
        inputs.append(Typed(text: text, reads: reads, secret: secret, tappedId: tappedId))
        return try reading.get()
    }
}
