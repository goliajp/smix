// `toHaveCount(0)` passes only on a tree that read the app: a tree whose
// one window is the status bar's says nothing about the app's elements.
// The FFI handles are fakes; the tree is judged by the real core.

import SmixCoreFFIBindings
import XCTest
@testable import SmixSDK

private let node = #""bounds":{"x":0,"y":0,"w":1080,"h":2400},"enabled":true,"selected":false,"hasFocus":false,"visible":true"#

/// The tree read right after the element was found (reduced): the status
/// bar's window alone.
private let statusBarOnly = #"{"rawType":"android.view.WindowRoot",\#(node),"unreadableWindows":0,"children":[{"rawType":"android.widget.FrameLayout",\#(node),"window":{"kind":"system","package":"com.android.systemui","focused":false},"children":[]}]}"#

/// A raw iOS tree: one app's own tree, never a window stack.
private let iosWithoutTheElement = #"{"rawType":"application","identifier":"com.example.app",\#(node),"children":[]}"#

private final class OneTreeDriver: SmixDriver, @unchecked Sendable {
    private let json: String

    init(_ json: String) {
        self.json = json
        super.init(noHandle: NoHandle())
    }
    required init(unsafeFromHandle handle: UInt64) { fatalError("a fake has no handle") }

    override func tree(cancel: CancelToken?) async throws -> String { json }
}

private final class IdleSession: SmixSession, @unchecked Sendable {
    init() { super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("a fake has no handle") }
}

final class ACountOfZeroOnAScreenNotReadTests: XCTestCase {
    private func gone(on tree: String) async throws {
        let app = App(bundleId: "com.example.app", driver: OneTreeDriver(tree), session: IdleSession())
        try await app.find(.id("compose_input")).toHaveCount(0, timeout: .milliseconds(300))
    }

    func testAZeroOnTheStatusBarAloneIsNotAPass() async {
        do {
            try await gone(on: statusBarOnly)
            XCTFail("a tree without the app answers nothing about its elements")
        } catch {
            let failure = error as? ExpectationFailure
            XCTAssertEqual(failure?.code, .screenNotRead, "\(error)")
            XCTAssertTrue(failure?.message.contains("com.android.systemui") == true, "\(error)")
            XCTAssertTrue(
                failure?.message.contains("the last look did not read the app's screen") == true,
                "\(error)"
            )
        }
    }

    func testAZeroOnAnIosTreeIsAPass() async throws {
        try await gone(on: iosWithoutTheElement)
    }
}
