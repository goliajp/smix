import XCTest
@testable import SmixRunnerCore

// Verifies the tap mode that makes RN Pressable onPress fire reliably.
//
// Root cause: `TapRoute.resolveAndTap` drives `XCUIElement.tap()`, which
// synthesises pointerDown/pointerUp through Apple's gesture recognizer
// chain. RN Pressable's `RCTTouchHandler` UIGestureRecognizer, registered
// on the native side, gets that synthesised gesture cancelled or routed
// past it — so the JS-thread `onPress` callback never fires reliably.
//
// The fix is a third TapMode — `.daemonProxySynthesize` — alongside
// `.resolve` and `.resolveAndTap`. The UITests-side tapHandler dispatches
// that mode through the EventSynthesizer path
// (`XCSynthesizedEventRecord` + `XCPointerEventPath` +
// `XCTRunnerDaemonSession.daemonProxy._XCT_synthesizeEvent:completion:`
// via ObjC dlsym, the same route tap-at-norm-coord takes): the runner
// resolves the element's frame centre coord, then emits a raw IOKit-level
// touch event with NO XCUIElement-owner metadata, which UIKit's standard
// hit-test routes through RN's `RCTTouchHandler` UIGestureRecognizer →
// Pressable onPress fires.
//
// This test verifies the Core-layer wire: decode accepts the new mode
// string, the request carries it through, and the response builder
// serialises the matched envelope unchanged (no new fields on the
// response — the mode is request-only).

final class TapRouteG8FixTests: XCTestCase {
    // -- decode --

    func test_decode_modeDaemonProxySynthesize_returnsRequest() throws {
        let body = Data(#"{"selector":{"text":"Sign In"},"mode":"daemonProxySynthesize"}"#.utf8)
        let req = try TapRoute.decode(body)
        XCTAssertEqual(req.mode, .daemonProxySynthesize)
        XCTAssertEqual(req.selector.raw, "Sign In")
    }

    func test_decode_modeDaemonProxySynthesize_rawValueRoundTrip() {
        // Wire-format invariant: SDK side must be able to construct the
        // request with `"mode":"daemonProxySynthesize"` exactly.
        XCTAssertEqual(TapRoute.TapMode.daemonProxySynthesize.rawValue, "daemonProxySynthesize")
        XCTAssertEqual(
            TapRoute.TapMode(rawValue: "daemonProxySynthesize"),
            .daemonProxySynthesize
        )
    }

    // -- backward compat: existing modes still decode --

    func test_decode_existingModes_unaffected() throws {
        let bodyResolve = Data(#"{"selector":{"text":"General"},"mode":"resolve"}"#.utf8)
        XCTAssertEqual(try TapRoute.decode(bodyResolve).mode, .resolve)
        let bodyResolveAndTap = Data(#"{"selector":{"text":"General"},"mode":"resolveAndTap"}"#.utf8)
        XCTAssertEqual(try TapRoute.decode(bodyResolveAndTap).mode, .resolveAndTap)
        let bodyDefault = Data(#"{"selector":{"text":"General"}}"#.utf8)
        XCTAssertEqual(try TapRoute.decode(bodyDefault).mode, .resolveAndTap)
    }

    // -- a failure is no "not there" --

    func test_aTapThatFailed_isNotAnsweredAsNotFound() async throws {
        let button = RouteSelector.id("go")
        let answers = [
            (TapRoute.notFound(selector: button), 404, "not_found"),
            (TapRoute.touchFailed(selector: button), 409, "touch_failed"),
            (TapRoute.lookFailed(selector: button), 503, "look_failed"),
        ]
        for (answer, status, error) in answers {
            XCTAssertEqual(answer.statusCode.code, status)
            let said = try await JSONSerialization.jsonObject(with: answer.bodyData) as? [String: Any]
            XCTAssertEqual(said?["error"] as? String, error)
            XCTAssertEqual(said?["selector"] as? [String: String], ["id": "go"])
        }
    }

    // -- response wire-compat --
    //
    // The mode is request-only; the response is the same top-level
    // `TapResult` envelope (`matchedLabel` + optional frame/appFrame/
    // stages) whichever mode path produced it.

    func test_success_matchedLabel_envelopeUnchanged() async throws {
        let resp = TapRoute.success(matchedLabel: "Sign In")
        XCTAssertEqual(resp.statusCode, .ok)
        let bodyStr = try await String(decoding: resp.bodyData, as: UTF8.self)
        XCTAssertTrue(bodyStr.contains(#""ok":true"#), bodyStr)
        XCTAssertTrue(bodyStr.contains(#""matchedLabel":"Sign In""#), bodyStr)
    }
}
