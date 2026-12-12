import XCTest
import SmixRunnerCore

struct RunnerActions {
  let app: XCUIApplication
  let bundleId: String
  let resolveApp: @Sendable () async -> XCUIApplication
  let cachedAppFrame: CGRect
  var tapHandler: SmixRunnerServer.TapHandler {
    { req, scope in
      // Per-request target-app rebind.
      let app = await resolveApp()
      // Tap navigates / changes focus; invalidate keyboard cache.
      invalidateKeyboardFocus()
      return SmixRunnerUITests.tapElement(on: app, request: req, scope: scope, cachedAppFrame: cachedAppFrame)
    }
  }

  var snapshotHandler: SmixRunnerServer.SnapshotHandler {
    { scope in
      // Per-request target-app rebind: previously `app` captured
      // whichever process was foreground at runner boot (often
      // Settings / Preferences), so every `/tree` returned
      // snapshot_unavailable once that process backgrounded. The
      // client's `App-Bundle-Id` header rebinds per request; missing
      // header falls back to the cached boot-time app.
      let app = await resolveApp()
      return SmixRunnerUITests.snapshot(of: app, scope: scope, bundleId: bundleId, cachedAppFrame: cachedAppFrame)
    }
  }

    // Resolve text-only selectors via the same
    // predicate as tapHandler, then call XCUIElement.typeText /
    // .clearAndEnterText / app.typeKey for pressKey. All three are
    // best-effort: false return means element not found (404) or
    // unsupported key (400); the SDK surfaces these via the same
    // ExpectationFailure shape as tap.
    // Keyboard ops via XCTest daemon fast path
    // (XCTRunnerDaemonSession.sharedSession.daemonProxy._XCT_sendString...).
    // Daemon proxy types into whatever element is currently focused — much
    // faster than XCUIElement.typeText (which does per-char roundtrips
    // through the test target's main thread). For a non-`_focused_`
    // selector, the handler first taps the matching typable element to
    // give it focus, then submits the string to the daemon; with no
    // matching element it answers not found and types nothing.
  var fillHandler: SmixRunnerServer.FillHandler {
    { selectorText, text, scope, dispatch, clearFirst, typingFrequency in
      let app = await resolveApp()  // Per-request target-app rebind.
      return await smixFill(on: app, selectorText: selectorText, text: text, scope: scope,
                            dispatch: dispatch, clearFirst: clearFirst, typingFrequency: typingFrequency)
    }
  }

  var clearHandler: SmixRunnerServer.ClearHandler {
    { selectorText, scope in
      let app = await resolveApp()  // Per-request target-app rebind.
      return await smixClear(on: app, selectorText: selectorText, scope: scope)
    }
  }

  var pressKeyHandler: SmixRunnerServer.PressKeyHandler {
    { key in
      return await smixPressKey(key)
    }
  }

    // /find: XCUIElement query for "does this label/identifier
    // exist", without paying the cost of XCUIApplication.snapshot() +
    // serialization. Used by SDK `expect.toBeVisible()` for simple
    // text selectors. Returns boolean.
  var findHandler: SmixRunnerServer.FindHandler {
    { selectorText, scope, requireOnScreen in
      let app = await resolveApp()  // Per-request target-app rebind.
      return SmixRunnerUITests.findElement(on: app, selectorText: selectorText, scope: scope,
                              requireOnScreen: requireOnScreen, bundleId: bundleId)
    }
  }

    // System popup sense. Popup sensing is a core flat capability, not
    // driver-specific; the handler enumerates SpringBoard alerts /
    // sheets / dialogs AND the bound app's own alert / sheet / dialog /
    // popover (the structural iOS modal types) into Popup POCOs.
    // The route owns envelope serialization + guarded fallback (sense
    // failure ⇒ empty popups, NOT 5xx). `scope` is the `?include=`
    // query value; both nil and "all-windows" reach the same
    // enumeration today (SpringBoard popups and bound-app modals are
    // each enumerated from their own XCUIApplication query path, so
    // the see-through flag does not change the source set — the
    // parameter is plumbed for forward compatibility mirroring /tree /
    // /find / /tap).
  var systemPopupsHandler: SmixRunnerServer.SystemPopupsHandler {
    { scope in
      return smixGuarded("system-popups") {
        collectSystemPopups(
          app: app, bundleId: bundleId,
          includeAllWindows: scope == "all-windows"
        )
      } ?? []
    }
  }

    // POST /system-popup-action handler — the act side. Walks
    // the same SpringBoard / bound-app scan order collectSystemPopups
    // uses (alerts → sheets → bound-app alerts/sheets/dialogs/popovers)
    // so popup.id derivation (container.identifier fallback "popup-N"
    // by global out-count) and button.id derivation (b.identifier
    // fallback "b-N" by intra-popup index) round-trip from enumerate.
    // Matched button frame center → SmixEventRecord pointer touch →
    // SmixRunnerDaemonProxy.shared.synthesize (the daemonProxy dlsym
    // chain — private symbols are reached via dlsym, never
    // hard-linked) so SpringBoard alert handlers
    // and RN onPress both fire reliably. Match miss ⇒ .notFound;
    // synthesize raise inside smixGuarded ⇒ .notFound (caller can
    // re-enumerate + retry).
  var systemPopupActionHandler: SmixRunnerServer.SystemPopupActionHandler {
    { popupId, buttonId in
      let outcome: SmixRunnerServer.SystemPopupActionOutcome? =
        smixGuarded("system-popup-action") {
          findAndTapSystemPopupButton(
            app: app, bundleId: bundleId,
            popupId: popupId, buttonId: buttonId
          )
        }
      return outcome ?? .notFound
    }
  }

    // POST /foreground handler. Instantiates a fresh
    // XCUIApplication(bundleIdentifier:) — NOT the runner-bound `app` from
    // line 537 (caller-supplied bundleId may differ from runner bound app
    // when test switches apps mid-flow). XCUIApplication.activate is
    // Apple synchronous fire-and-forget; the handler returns true on
    // "activate request dispatched" (XCUITest didn't throw), not on
    // "app truly frontmost" — verifying "really in foreground" is a
    // sense-layer job and belongs to the caller (which runs app.tree() /
    // app.findOne afterwards). smixGuarded wraps the activate call so a
    // vanished-bundle NSException surfaces as `false` instead of crashing
    // the runner.
  var foregroundHandler: SmixRunnerServer.ForegroundHandler {
    { bundleId in
      // `.activate()` is main-actor-isolated on iOS 26+ SDKs; hop
      // through `SmixRunnerServer.onMain`. The `smixGuarded`
      // NSException trampoline stays inside the main hop so a
      // vanished-bundle exception surfaces as `false` instead of
      // crashing the runner.
      let outcome: Bool? = await SmixRunnerServer.onMain {
        smixGuarded("foreground") {
          XCUIApplication(bundleIdentifier: bundleId).activate()
          return true
        }
      }
      return outcome ?? false
    }
  }
}
