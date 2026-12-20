// Locator actor with a host-side poll loop.
//
// Playwright-style: `app.find(.text("Welcome")).toBeVisible(timeout:)`.
// Each `.toBe…(...)` call polls the runtime snapshot at 250ms tick
// until either the predicate succeeds or the timeout deadline is hit.
// On timeout, throws [`ExpectationFailure`] with code = `.timeout` or
// `.elementNotFound` populated with the last seen tree's visibleElements.

import Foundation
import SmixCoreFFIBindings
import SmixRunnerCore
#if canImport(CoreGraphics)
import CoreGraphics
#endif

/// A deferred locator. Created by [`App.find`]. Each `.toBe…(...)` call
/// dispatches a poll loop and throws [`ExpectationFailure`] on timeout.
public actor Locator {
    private let app: App
    private let selector: Selector

    /// Poll tick — 250ms matches Rust smix-sdk default + Playwright.
    static let pollTick: Duration = .milliseconds(250)

    public init(app: App, selector: Selector) {
        self.app = app
        self.selector = selector
    }

    /// Expect the element to become visible within `timeout`. Polls
    /// the runtime snapshot at 250ms intervals; success on first hit
    /// where the resolver returns at least one match.
    ///
    /// Throws [`ExpectationFailure`] with `code: .timeout` on deadline
    /// (populates `visibleElements` from the last polled tree).
    public func toBeVisible(timeout: Duration = TargetLook.usual) async throws {
        try await poll(
            timeout: timeout,
            predicate: { tree, match in
                guard let match else { return false }
                return tree.findById(match)?.visible ?? false
            }
        )
    }

    /// Expect the element to contain `text` as a substring of either
    /// its `label`, `title`, or `text` field within `timeout`.
    public func toContainText(_ text: String, timeout: Duration = TargetLook.usual) async throws {
        try await poll(
            timeout: timeout,
            predicate: { tree, match in
                guard let match, let node = tree.findById(match) else { return false }
                if node.label?.contains(text) == true { return true }
                if node.title?.contains(text) == true { return true }
                if node.text?.contains(text) == true { return true }
                return false
            }
        )
    }

    /// Expect the resolver to find exactly `n` matches within `timeout`.
    /// A count of zero on a tree that holds no window of the app says
    /// nothing; it fails `screenNotRead` if the last look did not read the app.
    public func toHaveCount(_ n: Int, timeout: Duration = TargetLook.usual) async throws {
        let budget = PollBudget(limit: timeout.seconds)
        var lastTree = try await app.snapshotForLocator().tree
        var lastCount = 0
        var unread: String?
        while true {
            let began = budget.look()
            let (matchCount, treeJson) = try await app.matchCount(for: selector)
            lastCount = matchCount
            unread = n == 0 && matchCount == 0 ? try app.unreadNote(treeJson, selector) : nil
            if matchCount == n && unread == nil {
                return
            }
            if budget.spent(by: began) { break }
            try await Task.sleep(for: Self.pollTick)
            lastTree = try await app.snapshotForLocator().tree
        }
        if let unread {
            throw ExpectationFailure(
                code: .screenNotRead,
                message: "expected 0 matches, but the last look did not read the app's screen: \(unread)",
                selector: selector,
                visibleElements: lastTree.flatten().prefix(20).map { $0 },
                suggestions: ["look again once the app is in front"]
            )
        }
        throw ExpectationFailure(
            code: .assertionFailed,
            message: "expected \(n) matches, last poll saw \(lastCount)",
            selector: selector,
            visibleElements: lastTree.flatten().prefix(20).map { $0 },
            suggestions: [
                "increase `timeout` if render is slow",
                "verify the selector matches the expected count in the current tree",
            ]
        )
    }

    /// Expect the matched element's `label` to equal the given string.
    public func toHaveLabel(_ label: String, timeout: Duration = TargetLook.usual) async throws {
        try await poll(
            timeout: timeout,
            predicate: { tree, match in
                guard let match, let node = tree.findById(match) else { return false }
                return node.label == label
            }
        )
    }

    // MARK: - shared poll helper

    /// Poll snapshot + FFI resolve until `predicate(tree, firstMatchId)`
    /// returns true OR `timeout` expires. On expiry, throws
    /// `ExpectationFailure(.timeout)` populated with last seen tree.
    private func poll(
        timeout: Duration,
        predicate: (A11yNode, String?) -> Bool
    ) async throws {
        let budget = PollBudget(limit: timeout.seconds)
        var lastTree = try await app.snapshotForLocator().tree

        while true {
            let began = budget.look()
            let snapshot = try await app.snapshotForLocator()
            lastTree = snapshot.tree
            let firstMatch = try await app.firstMatchId(for: selector, treeJson: snapshot.json)
            if predicate(lastTree, firstMatch) {
                return
            }
            if budget.spent(by: began) { break }
            try await Task.sleep(for: Self.pollTick)
        }

        // timeout expired — emit ExpectationFailure with last tree.
        throw ExpectationFailure(
            code: .timeout,
            message: "timed out after \(timeout) waiting for assertion",
            selector: selector,
            visibleElements: lastTree.flatten().prefix(20).map { $0 },
            suggestions: [
                "verify the selector resolves at all (try `.tap(...)` first)",
                "increase `timeout` if render is slow",
                "use `.toContainText(...)` if the label exists but doesn't match strictly",
            ]
        )
    }
}

// MARK: - Duration → TimeInterval bridge

extension Duration {
    /// Convert to `TimeInterval` (seconds, double) for `Date` arithmetic.
    var seconds: TimeInterval {
        let (s, attos) = components
        return Double(s) + Double(attos) / 1e18
    }
}

// MARK: - App helpers used by Locator (not part of public API)

extension App {
    /// Capture snapshot — used by Locator poll loops.
    internal func snapshotForLocator() async throws -> (json: String, tree: A11yNode) {
        try await runtimeSnapshot()
    }

    /// FFI resolve to find the first match id (or nil) — used by
    /// Locator poll loops.
    internal func firstMatchId(for selector: Selector, treeJson: String) throws -> String? {
        let selectorJson = try encodeSelector(selector)
        let matches: [String]
        do {
            matches = try resolveSelector(treeJson: treeJson, selectorJson: selectorJson)
        } catch {
            throw ExpectationFailure(
                code: .driverError,
                message: "FFI resolveSelector raised: \(error)",
                selector: selector
            )
        }
        return matches.first
    }

    /// FFI resolve to count matches — used by `toHaveCount`.
    ///
    /// Uses the dedicated `resolveSelectorCount` (returns `UInt32`)
    /// rather than counting `resolveSelector`'s `[String]`. Index
    /// modifiers are skipped, per Playwright "match all" semantics —
    /// same behaviour as the Kotlin and TS SDKs.
    internal func matchCount(for selector: Selector) async throws -> (Int, String) {
        let treeJson = try await runtimeSnapshot().json
        let selectorJson = try encodeSelector(selector)
        let count: UInt32
        do {
            count = try resolveSelectorCount(treeJson: treeJson, selectorJson: selectorJson)
        } catch {
            throw ExpectationFailure(
                code: .driverError,
                message: "FFI resolveSelectorCount raised: \(error)",
                selector: selector
            )
        }
        return (Int(count), treeJson)
    }

    /// What `treeJson` did not read of the app, `nil` when it read it.
    nonisolated internal func unreadNote(_ treeJson: String, _ selector: Selector) throws -> String? {
        do {
            return try screenUnread(treeJson: treeJson)
        } catch {
            throw ExpectationFailure(
                code: .driverError,
                message: "FFI screenUnread raised: \(error)",
                selector: selector
            )
        }
    }

    /// FFI resolve to fetch matched node labels — symmetric with Kotlin /
    /// TS labelsResolver path. Currently unused by Swift Locator (which
    /// uses snapshot-based predicate for toHaveLabel via findById), but
    /// exposed for consumer test authors who want per-match label access
    /// without round-tripping ids.
    internal func matchLabels(for selector: Selector) async throws -> [String] {
        let treeJson = try await runtimeSnapshot().json
        let selectorJson = try encodeSelector(selector)
        do {
            return try resolveSelectorLabels(treeJson: treeJson, selectorJson: selectorJson)
        } catch {
            throw ExpectationFailure(
                code: .driverError,
                message: "FFI resolveSelectorLabels raised: \(error)",
                selector: selector
            )
        }
    }
}
