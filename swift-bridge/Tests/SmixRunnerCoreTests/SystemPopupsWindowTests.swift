import XCTest
import FlyingFox
#if canImport(CoreGraphics)
import CoreGraphics
#endif
@testable import SmixRunnerCore

extension SystemPopupsRouteTests {
  // Bound-app NON-main-window extension. Enumerating the four iOS standard
  // modal types (alert/sheet/dialog/popover) is not enough: a RN custom
  // overlay such as expo-dev-menu is NOT typed as any of them — it renders as a separate
  // non-main bound-app window (XCUIElement.ElementType.window) which the
  // type-keyed enumeration missed. The runner therefore additionally
  // enumerates `app.windows.allElementsBoundByIndex` skipping index 0
  // (the primary app window) and emits each surviving entry with
  // type="window", source=bundleId. The wire layer must round-trip this
  // verbatim — no special-casing, decision still in the upper layer.

  // Assertion 10: type="window" round-trips through the wire layer
  // unchanged. The serializer is type-string-transparent so any new core
  // popup type lands on the wire as-is.
  func test_systemPopups_windowType_serializesVerbatim() async throws {
    let port = try await freePort()
    let server = SmixRunnerServer()

    let popup = SystemPopupsRoute.Popup(
      id: "p-win",
      type: "window",
      source: "com.example.app",
      title: "This is the developer menu.",
      body: "",
      buttons: [
        SystemPopupsRoute.PopupButton(
          id: "b-close", label: "Close", role: "default",
          dangerous: false, outcomeHint: nil),
      ])

    let runTask = Task {
      try await server.runForever(
        port: port,
        tapHandler: { _, _ in .notFound },
        snapshotHandler: { _ in nil },
        systemPopupsHandler: { _ in [popup] }
      )
    }
    defer { runTask.cancel() }
    try await waitUp(port)

    let (body, _) = try await URLSession.shared.data(
      from: URL(string: "http://127.0.0.1:\(port)/system-popups")!)
    let obj = try JSONSerialization.jsonObject(with: body) as? [String: Any]
    let popups = obj?["popups"] as? [[String: Any]]
    XCTAssertEqual(popups?.count, 1)
    XCTAssertEqual(popups?.first?["type"] as? String, "window",
      "window type round-trips through wire")
    XCTAssertEqual(popups?.first?["source"] as? String,
      "com.example.app",
      "in-app bundleId source round-trips on window-typed popup")

    await shutdown(port, runTask)
  }

  // Assertion 11: a window-typed popup with multiple buttons (the
  // expo-dev-menu shape: Close / Continue / Reload / Fast refresh / …)
  // preserves order and dangerous=false default-role buttons through the
  // wire. The upper layer (AI / e2e) decides which button to press; the
  // route does not pick.
  func test_systemPopups_windowType_multiButtonShape_preserved() async throws {
    let port = try await freePort()
    let server = SmixRunnerServer()

    let popup = SystemPopupsRoute.Popup(
      id: "p-devmenu",
      type: "window",
      source: "com.example.app",
      title: "This is the developer menu.",
      body: "It gives you access to useful tools in development builds.",
      buttons: [
        SystemPopupsRoute.PopupButton(
          id: "b-close", label: "Close", role: "default",
          dangerous: false, outcomeHint: nil),
        SystemPopupsRoute.PopupButton(
          id: "b-continue", label: "Continue", role: "default",
          dangerous: false, outcomeHint: nil),
        SystemPopupsRoute.PopupButton(
          id: "b-reload", label: "Reload", role: "default",
          dangerous: false, outcomeHint: nil),
        SystemPopupsRoute.PopupButton(
          id: "b-toggle", label: "Toggle element inspector", role: "default",
          dangerous: false, outcomeHint: nil),
      ])

    let runTask = Task {
      try await server.runForever(
        port: port,
        tapHandler: { _, _ in .notFound },
        snapshotHandler: { _ in nil },
        systemPopupsHandler: { _ in [popup] }
      )
    }
    defer { runTask.cancel() }
    try await waitUp(port)

    let (body, _) = try await URLSession.shared.data(
      from: URL(string: "http://127.0.0.1:\(port)/system-popups")!)
    let obj = try JSONSerialization.jsonObject(with: body) as? [String: Any]
    let p0 = (obj?["popups"] as? [[String: Any]])?.first ?? [:]
    XCTAssertEqual(p0["type"] as? String, "window")
    let buttons = p0["buttons"] as? [[String: Any]]
    XCTAssertEqual(buttons?.count, 4, "4-button dev-menu shape preserved")
    XCTAssertEqual(buttons?[0]["label"] as? String, "Close",
      "order preserved: Close first")
    XCTAssertEqual(buttons?[3]["label"] as? String, "Toggle element inspector",
      "order preserved: Toggle element inspector last")
    XCTAssertTrue(buttons?[0]["outcomeHint"] is NSNull,
      "no auto outcomeHint on window-typed popups (decision in upper layer)")

    await shutdown(port, runTask)
  }

  // Assertion 12: mixed list — SpringBoard alert + in-app sheet + in-app
  // popover + in-app window — all four shapes coexist in one envelope.
  // List order, type field, and source field all round-trip per popup.
  func test_systemPopups_mixedList_includesWindowType() async throws {
    let port = try await freePort()
    let server = SmixRunnerServer()

    let sbAlert = SystemPopupsRoute.Popup(
      id: "p-sb",
      type: "alert",
      source: "com.apple.springboard",
      title: "Open in “X”?", body: "",
      buttons: [
        SystemPopupsRoute.PopupButton(
          id: "b-c", label: "Cancel", role: "cancel",
          dangerous: false, outcomeHint: nil),
        SystemPopupsRoute.PopupButton(
          id: "b-o", label: "Open", role: "default",
          dangerous: false, outcomeHint: "scheme-confirm-affirm"),
      ])
    let inAppSheet = SystemPopupsRoute.Popup(
      id: "p-app", type: "sheet",
      source: "com.example.app",
      title: "", body: "", buttons: [])
    let inAppPopover = SystemPopupsRoute.Popup(
      id: "p-pop", type: "popover",
      source: "com.example.app",
      title: "Tip", body: "", buttons: [])
    let inAppWindow = SystemPopupsRoute.Popup(
      id: "p-win", type: "window",
      source: "com.example.app",
      title: "This is the developer menu.", body: "",
      buttons: [
        SystemPopupsRoute.PopupButton(
          id: "b-close", label: "Close", role: "default",
          dangerous: false, outcomeHint: nil),
      ])

    let runTask = Task {
      try await server.runForever(
        port: port,
        tapHandler: { _, _ in .notFound },
        snapshotHandler: { _ in nil },
        systemPopupsHandler: { _ in
          [sbAlert, inAppSheet, inAppPopover, inAppWindow]
        }
      )
    }
    defer { runTask.cancel() }
    try await waitUp(port)

    let (body, _) = try await URLSession.shared.data(
      from: URL(string: "http://127.0.0.1:\(port)/system-popups")!)
    let obj = try JSONSerialization.jsonObject(with: body) as? [String: Any]
    let popups = obj?["popups"] as? [[String: Any]]
    XCTAssertEqual(popups?.count, 4, "all four popups present")
    XCTAssertEqual(popups?[0]["type"] as? String, "alert")
    XCTAssertEqual(popups?[0]["source"] as? String, "com.apple.springboard")
    XCTAssertEqual(popups?[1]["type"] as? String, "sheet")
    XCTAssertEqual(popups?[2]["type"] as? String, "popover")
    XCTAssertEqual(popups?[3]["type"] as? String, "window",
      "window-typed in-app popup is the fourth shape")
    XCTAssertEqual(popups?[3]["source"] as? String,
      "com.example.app",
      "window-typed popup carries the bound-app bundleId")

    await shutdown(port, runTask)
  }
}
