// App actor — drives the act/sense pipeline over the FFI driving
// surface. A tap is: driver.tree() → FFI resolveSelector → session.tapById.
//
// App holds both an FFI `SmixDriver` (tree / list) and an FFI
// `SmixSession` (act): a single tap uses the driver to snapshot and the
// session to act, so both handles are required.

import Foundation
import SmixCoreFFIBindings
import SmixRunnerCore

/// What a field read after typing into it.
public typealias TypedRead = TypedReadFfi

/// A handle to a running app on the simulator. All methods are async
/// + Sendable to interop with Swift Concurrency.
///
/// Constructed via [`Smix.launchApp(_:port:)`]. Holds an FFI
/// [`SmixDriver`] (accessibility tree, session listing) and an FFI
/// [`SmixSession`] (acting on the target app), both speaking to the
/// smix runner over the FFI boundary.
public actor App {
    private let bundleId: String
    private let driver: SmixDriver
    private let session: SmixSession

    public init(bundleId: String, driver: SmixDriver, session: SmixSession) {
        self.bundleId = bundleId
        self.driver = driver
        self.session = session
    }

    /// Bundle identifier of the running target.
    public func bundleIdentifier() -> String { bundleId }

    // ---- act methods --------------------------------------------------

    /// Tap on the first element matching `selector`. Captures an a11y
    /// snapshot via the driver, resolves the selector via the Rust FFI
    /// core, picks the first match, and taps it by accessibility id.
    ///
    /// The target is looked for until `timeout` is over; `.zero` looks once.
    /// The runner looks for the element it names for what is left of
    /// `timeout` after the tree look.
    ///
    /// Throws when the element has no identifier or the runner did not tap it.
    /// Throws [`ExpectationFailure`] with `code: .notVisible` when the
    /// runner's last look saw the element and no touch reached it, and with
    /// `code: .screenNotRead` when the runner's time ran out before any look
    /// was read.
    /// Throws [`ExpectationFailure`] with `code: .elementNotFound` when the
    /// last look still has zero matches — populates `visibleElements`
    /// with the first 20 nodes from the current tree for AI agent
    /// diagnosis.
    public func tap(_ selector: Selector, timeout: Duration = TargetLook.usual) async throws {
        let (id, left) = try await lookForFirst(selector, timeout: timeout) { tree, wanted in
            try self.identifiers(tree, wanted, of: selector).first
        }
        guard !id.isEmpty else {
            throw notActedOn(
                selector,
                "tap: the element that matched has no identifier, and this binding taps by identifier")
        }
        guard try await tapById(id, left, of: selector) else {
            throw notActedOn(selector, "tap: \(try encodeSelector(selector)) \(notTapped)")
        }
    }

    /// Find the field, tap it, empty it, then type. Returns what the field
    /// read. Throws when the element has no identifier, when the tap did not
    /// reach it, when text was still seen in the field after clearing it,
    /// when the keyboard focus was not seen in it, or when it reads other
    /// text with the focus judged in it. A runner older than this SDK can
    /// type without seeing the focus there: unless `focusJudged` is `in` or
    /// `inBox`, the text may then have gone to another field, and the
    /// reading is not `matched`.
    ///
    /// The field is looked for until `timeout` is over; `.zero` looks once.
    /// The runner looks for the element it taps for what is left of
    /// `timeout` after the tree look. Emptying the field, typing and reading
    /// it back are not under `timeout`; the runner has its own limits for them.
    ///
    /// Use `reads` when the field rewrites the typed text, and `secret` to
    /// keep its contents out of failures.
    ///
    /// Throws `DriveError`, with nothing typed, when what it matched neither
    /// is nor holds what smix reads as a text field and another element
    /// carries the same identifier, unless the selector matched a field with
    /// that identifier too.
    @discardableResult
    public func fill(
        _ selector: Selector,
        _ text: String,
        timeout: Duration = TargetLook.usual,
        reads: String? = nil,
        secret: Bool = false
    ) async throws -> TypedRead {
        guard selector != .focused else {
            throw notActedOn(
                selector, "fill names a field. To type where the keyboard focus is, use inputText")
        }
        let (id, left) = try await lookForFirst(selector, timeout: timeout) { tree, wanted in
            do {
                return try fillIdentifier(treeJson: tree, selectorJson: wanted, secret: secret)
            } catch {
                // JSON it cannot read is told in the words a tap has for it
                _ = try self.identifiers(tree, wanted, of: selector)
                throw error
            }
        }
        guard !id.isEmpty else {
            throw notActedOn(
                selector,
                "fill: the element that matched has no identifier, and this binding names a field "
                    + "by its identifier. To type where the keyboard focus is, use inputText")
        }
        guard try await tapById(id, left, of: selector) else {
            let named = secret ? "the element" : try encodeSelector(selector)
            throw notActedOn(selector, "fill: \(named) \(notTapped); nothing was typed")
        }
        return try await session.fill(text: text, tappedId: id, reads: reads, secret: secret, cancel: nil)
    }

    /// Type where the keyboard focus is, after what is there. Clears nothing
    /// and moves no cursor. Returns what the field read.
    @discardableResult
    public func inputText(
        _ text: String, reads: String? = nil, secret: Bool = false
    ) async throws -> TypedRead {
        try await session.inputText(text: text, reads: reads, secret: secret, tappedId: nil, cancel: nil)
    }

    /// Press a hardware-like key.
    public func pressKey(_ key: KeyName) async throws {
        try await session.pressKey(key: key.wireName, cancel: nil)
    }

    private func notActedOn(_ selector: Selector, _ message: String) -> ExpectationFailure {
        ExpectationFailure(code: .elementNotFound, message: message, selector: selector)
    }

    /// The session's tap, an element it saw and could not touch, or a time
    /// that ran out before any look was read, thrown as the failure of
    /// `selector`.
    private func tapById(_ id: String, _ left: UInt64, of selector: Selector) async throws -> Bool {
        func failure(_ code: FailureCode, _ detail: String, _ hint: String?) -> ExpectationFailure {
            ExpectationFailure(code: code, message: detail, selector: selector, suggestions: hint.map { [$0] } ?? [])
        }
        do {
            return try await session.tapById(id: id, lookBoundMs: left, cancel: nil)
        } catch DriveError.Transport(let detail, let code, _, let hint) where code == FailureCode.notVisible.rawValue {
            throw failure(.notVisible, detail, hint)
        } catch DriveError.Transport(let detail, let code, _, let hint) where code == FailureCode.screenNotRead.rawValue {
            throw failure(.screenNotRead, detail, hint)
        }
    }

    private var notTapped: String {
        "was found in the tree and the runner did not find it in its last look, also when its time "
            + "past the timeout ran out after that look"
    }

    /// Looks for `selector` again while it is not there, until a look that
    /// began after `timeout` still misses. Any other failure ends the look.
    /// Returns the identifier found and the milliseconds left of `timeout`, at
    /// most the longest look a tap by id is sent with.
    private func lookForFirst(
        _ selector: Selector, timeout: Duration, picking pick: Pick
    ) async throws -> (String, UInt64) {
        let budget = PollBudget(limit: timeout.seconds)
        while true {
            let began = budget.look()
            do {
                let id = try await resolveFirstOrThrow(selector: selector, picking: pick)
                let left = budget.limit - Date().timeIntervalSince(budget.start)
                let most = Double(TargetLook.tapByIdBoundMaxMs)
                return (id, left > 0 ? UInt64(min(left * 1000, most)) : 0)
            } catch let miss as ExpectationFailure
                where miss.code == .elementNotFound && !budget.spent(by: began)
            {
                try await Task.sleep(for: Locator.pollTick)
            }
        }
    }

    /// The identifier to act by on a tree for a selector, both as JSON; `nil`
    /// when nothing matches.
    private typealias Pick = (_ treeJson: String, _ selectorJson: String) throws -> String?

    private func identifiers(
        _ treeJson: String, _ selectorJson: String, of selector: Selector
    ) throws -> [String] {
        do {
            return try resolveSelector(treeJson: treeJson, selectorJson: selectorJson)
        } catch {
            throw ExpectationFailure(
                code: .driverError,
                message: "FFI resolveSelector raised: \(error)",
                selector: selector
            )
        }
    }

    /// Shared snapshot + resolve + first-match-or-throw helper used by
    /// `tap` / `fill`. Returns the matched accessibility id. Throws
    /// [`ExpectationFailure`] with `code: .elementNotFound` populated with
    /// `visibleElements` on miss.
    ///
    /// `driver.tree()` returns the tree already as a JSON string in the
    /// exact shape the resolver takes, so it is fed straight to
    /// `pick` with no re-encode; the tree is only decoded on
    /// the miss path, to populate `visibleElements`.
    private func resolveFirstOrThrow(selector: Selector, picking pick: Pick) async throws -> String {
        let treeJson = try await driver.tree(cancel: nil)
        let selectorJson = try encodeSelector(selector)
        guard let firstId = try pick(treeJson, selectorJson) else {
            let tree = try decodeTree(treeJson, selector: selector)
            throw ExpectationFailure(
                code: .elementNotFound,
                message: "no candidates after spatial + index filters",
                selector: selector,
                visibleElements: tree.flatten().prefix(20).map { $0 },
                suggestions: [
                    "check `accessibilityIdentifier` is set on the target view",
                    "consider relaxing to `.text(...)` if the label is more stable than the id",
                ]
            )
        }
        return firstId
    }

    /// Internal helper — encode a selector to a JSON string for the FFI
    /// boundary. Throws ExpectationFailure(.driverError) on encode failure
    /// (which would be an SDK bug, not a test author issue).
    internal func encodeSelector(_ selector: Selector) throws -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        let selData: Data
        do {
            selData = try encoder.encode(selector)
        } catch {
            throw ExpectationFailure(
                code: .driverError,
                message: "JSON encode failed before FFI dispatch: \(error)",
                selector: selector
            )
        }
        guard let selStr = String(data: selData, encoding: .utf8) else {
            throw ExpectationFailure(
                code: .driverError,
                message: "JSON bytes not UTF-8 — SDK bug",
                selector: selector
            )
        }
        return selStr
    }

    /// Internal helper — decode the driver's tree JSON string into an
    /// `A11yNode`. Throws ExpectationFailure(.driverError) on decode failure
    /// (a wire / SDK bug at the FFI boundary).
    internal func decodeTree(_ json: String, selector: Selector? = nil) throws -> A11yNode {
        guard let data = json.data(using: .utf8) else {
            throw ExpectationFailure(
                code: .driverError,
                message: "tree JSON not UTF-8 — SDK bug",
                selector: selector
            )
        }
        do {
            return try JSONDecoder().decode(A11yNode.self, from: data)
        } catch {
            throw ExpectationFailure(
                code: .driverError,
                message: "tree JSON decode failed: \(error)",
                selector: selector
            )
        }
    }

    /// Swipe once across the middle of the screen. The direction is the
    /// way the finger moves: `.up` brings what is below into view.
    public func swipe(_ direction: SwipeDirection) async throws {
        try await session.swipeOnce(direction: direction.rawValue, cancel: nil)
    }

    /// Tap at a normalized coordinate (0..1) — escape hatch for targets
    /// with no accessibility semantics to select on.
    ///
    /// Both `nx` and `ny` must be in `[0.0, 1.0]` (normalized to the
    /// device's logical viewport). Out-of-range values throw
    /// [`ExpectationFailure`] with code `.assertionFailed`.
    public func tapAtCoord(_ nx: Double, _ ny: Double) async throws {
        guard nx >= 0.0, nx <= 1.0, ny >= 0.0, ny <= 1.0 else {
            throw ExpectationFailure(
                code: .assertionFailed,
                message: "tapAtCoord arguments out of [0,1] range: nx=\(nx), ny=\(ny)",
                suggestions: ["use normalized 0..1 — for raw points, divide by viewport size"]
            )
        }
        try await session.tapAtNormCoord(nx: nx, ny: ny, cancel: nil)
    }

    /// Terminate the running app.
    public func terminate() async throws {
        try await session.terminateApp(cancel: nil)
    }

    /// Terminate + launch the session's app in place.
    public func relaunch() async throws {
        try await session.relaunchApp(cancel: nil)
    }

    // ---- sense methods ------------------------------------------------

    /// Find a selector and return a deferred [`Locator`].
    public func find(_ selector: Selector) -> Locator {
        Locator(app: self, selector: selector)
    }

    /// Capture the current a11y tree.
    public func tree(scope: TreeScope = .focused) async throws -> A11yNode {
        try decodeTree(try await driver.tree(cancel: nil))
    }

    /// The tree as the library answered it, and decoded. Used by the Locator
    /// extension, which resolves in `json`: `tree` does not carry every
    /// field a selector can ask for.
    internal func runtimeSnapshot() async throws -> (json: String, tree: A11yNode) {
        let json = try await driver.tree(cancel: nil)
        return (json, try decodeTree(json))
    }

    /// Collect system popup windows (permission prompts / system alerts).
    public func systemPopups() async throws -> [SystemPopup] {
        let json = try await session.systemPopups(cancel: nil)
        guard let data = json.data(using: .utf8) else {
            throw ExpectationFailure(
                code: .driverError,
                message: "system-popups JSON not UTF-8 — SDK bug"
            )
        }
        do {
            return try JSONDecoder().decode([SystemPopup].self, from: data)
        } catch {
            throw ExpectationFailure(
                code: .driverError,
                message: "system-popups JSON decode failed: \(error)"
            )
        }
    }
}

/// Hardware-like keys the runner can synthesize.
public enum KeyName: String, Sendable, Codable, Equatable, CaseIterable {
    case `return`
    case delete
    case space
    case tab
    case escape
    case arrowUp, arrowDown, arrowLeft, arrowRight
    case home, lock, volumeUp, volumeDown
    case back
    case enter

    /// The name the runner knows this key by. All but `enter` are their own
    /// rawValue; `enter` is a synonym the FFI does not carry, so it maps to
    /// `return`, which is the same keystroke. Passing `rawValue` directly
    /// would send "enter", which the runner rejects.
    var wireName: String {
        switch self {
        case .enter: return "return"
        default: return rawValue
        }
    }
}

/// The way the finger moves in a swipe.
public enum SwipeDirection: String, Sendable, Codable, Equatable, CaseIterable {
    case up, down, left, right
}

/// What to walk when capturing the a11y tree.
public enum TreeScope: String, Sendable, Codable, Equatable {
    case focused
    case all
    case systemPopups
}
