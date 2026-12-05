import XCTest
import SmixRunnerCore

// SpringBoard popup enumeration. Popup sense is a core flat capability,
// not driver-specific; this helper returns the active SpringBoard alerts /
// sheets / dialogs as `SystemPopupsRoute.Popup` POCOs the route serializer
// wraps in the `{"ok":true,"popups":[…]}` envelope. Role classification is
// locale-invariant: only `userTestingAttributes` predicates are consulted
// (the same Apple-internal AX test attribute the setUp interruption
// monitor uses to find the cancel button). Dangerous flag =
// role==destructive OR a DANGEROUS_LABEL_TOKENS hit — the token list is
// a structural fallback for buttons that expose no destructive role.
private let DANGEROUS_LABEL_TOKENS: [String] = [
  "delete", "erase", "remove", "wipe", "destroy", "format", "reset",
]

private func isLabelDangerousSpringBoard(_ label: String) -> Bool {
  let lo = label.lowercased()
  for t in DANGEROUS_LABEL_TOKENS {
    if lo.contains(t) { return true }
  }
  return false
}

// /system-popups core sense — three tiers of enumeration, locale-invariant
// and runtime-agnostic:
//
//   1. SpringBoard's (`com.apple.springboard`) `.alerts/.sheets/.dialogs/
//      .popovers` — any system-level modal (custom scheme confirm, local
//      network, tracking transparency, system warnings, etc).
//   2. The bound app's `.alerts/.sheets/.dialogs/.popovers` — the four
//      iOS standard modal types (XCUIElement.ElementType raw 7/5/8/18).
//      Any standard app-side modal container matches here.
//   3. The bound app's NON-main windows (`app.windows[i≥1]`) — the
//      fallback for non-standard modals. Any self-drawn overlay, custom
//      portal, or third-party toast container appears as
//      XCUIElement.ElementType.window (raw 9) at binding index ≥ 1; the
//      main app window is always index 0 and is never a popup. This is
//      XCUITest's own structural (locale-invariant) main-vs-overlay
//      discriminator.
//
// The `source` field carries each popup's process bundleId so the upper
// layer can tell system popups from in-app ones.
//
// `outcomeHint` is auto-marked ONLY for the SpringBoard scheme-confirm
// pattern, via the locale-invariant userTestingAttributes path. Every
// other popup leaves it null and hands the decision back to the upper
// layer. Label-keyed patterns are forbidden here: recognizing a new
// pattern structurally must go through userTestingAttributes, an SF
// Symbol identifier, or container topology — never a literal English
// label, which would silently break under any other locale.
func collectSystemPopups(
  app: XCUIApplication,
  bundleId: String,
  includeAllWindows: Bool = false
) -> [SystemPopupsRoute.Popup] {
  let springboard = smixSystemUI()
  var out: [SystemPopupsRoute.Popup] = []
  #if !os(iOS)
    out += smixHeadsetSystemAlerts()
  #endif
  // Enumeration caps for buttons/staticTexts inside a bound-app window.
  // Heavy overlays like the RN expo-dev-menu carry 50+ buttons, and the
  // per-element `.exists` / `.label` / `.identifier` calls cost ~1-2 s
  // each — 60-120 s in total, past the SDK's drainPopups budget and
  // FlyingFox's 15 s socket timeout. So at most 40 buttons and 20 texts
  // per container: alerts, sheets, dialogs and popovers are far below it,
  // and a truncated dev-menu keeps what popup handling needs (the
  // affirmative-by-hint and the RN xmark sit early in the buttons).
  let consumeMaxButtons = 40
  let consumeMaxStaticTexts = 20
  // Overall wall-clock budget across containers. consume() has its own
  // local 5 s buttons / 3 s texts budgets, but those lack a cross-container
  // deadline: several containers (springboard.alerts/sheets +
  // app.alerts/sheets/dialogs/popovers) can sum past FlyingFox's 15 s
  // socket timeout and hang the runner's main thread. 11 s leaves margin
  // under that 15 s. Every container checks the deadline on entry to
  // consume; once it passes, remaining containers are skipped and a
  // partial result is returned.
  let collectSystemPopupsBudgetSeconds: TimeInterval = 11.0
  let collectStart = Date()
  func budgetExceeded() -> Bool {
    Date().timeIntervalSince(collectStart) >= collectSystemPopupsBudgetSeconds
  }
  func consume(
    _ container: XCUIElement, fallbackType: String, source: String
  ) {
    if budgetExceeded() { return }
    appendPopup(container, fallbackType: fallbackType, source: source,
                consumeMaxButtons: consumeMaxButtons, consumeMaxStaticTexts: consumeMaxStaticTexts, out: &out)
  }
  // SpringBoard side first (preserves emitted-order expectation: system
  // popup before in-app popup when both are present).
  for el in springboard.alerts.allElementsBoundByAccessibilityElement {
    consume(el, fallbackType: "alert", source: smixSystemUIBundle())
  }
  for el in springboard.sheets.allElementsBoundByAccessibilityElement {
    consume(el, fallbackType: "sheet", source: smixSystemUIBundle())
  }
  // an app in the background is not asked: each query on it waits 30 s.
  // Banners go last, so the `popup-N` ids the action walk derives still
  // count the same containers
  guard app.state == .runningForeground else { return out + collectBanners() }
  // Bound-app side: the structural iOS modal types
  // (alert / sheet / dialog / popover). The bound-app's own modal
  // surfaces here; the legacy SpringBoard-only path missed them.
  for el in app.alerts.allElementsBoundByAccessibilityElement {
    consume(el, fallbackType: "alert", source: bundleId)
  }
  for el in app.sheets.allElementsBoundByAccessibilityElement {
    consume(el, fallbackType: "sheet", source: bundleId)
  }
  for el in app.dialogs.allElementsBoundByAccessibilityElement {
    consume(el, fallbackType: "dialog", source: bundleId)
  }
  for el in app.popovers.allElementsBoundByAccessibilityElement {
    consume(el, fallbackType: "popover", source: bundleId)
  }
  // Phase 2: bound-app NON-main window. Enumerate every bound-app window
  // and emit indices ≥ 1 as window-typed popups. Index 0 is the primary
  // app window (root) — never a popup. `consume`'s `typeName` logic already
  // falls through to `fallbackType` for elementType not in
  // alert/.sheet/.dialog/.popover, so passing `fallbackType: "window"`
  // routes the entry to the correct wire type.
  //
  // Keyboard window filter: when an app (RN / UIKit / SwiftUI) presents
  // the on-screen keyboard, UIKit hosts it in a separate UIWindow that
  // lives at `app.windows[i ≥ 1]` alongside any genuine overlay. The
  // keyboard is NOT a popup — it has no dismiss affordance, no
  // outcomeHint surface, and the upper layer (typing flows / fill) wants
  // it on-screen, not drained. `XCUIElement.keyboards` (elementType
  // .keyboard, raw 70) is the locale-invariant structural probe: if a
  // non-main window's subtree contains a keyboard element, skip it.
  // The probe is structural (no label / locale dependency); it stays
  // correct across iOS versions, languages, and input modes (standard,
  // emoji, dictation, third-party keyboards).
  // Enumerating the bound app's non-main windows happens only when
  // `includeAllWindows` is explicitly opted into; it is skipped by default.
  // Heavy native overlays (RN expo-dev-menu, self-drawn modals) live in
  // this branch, and skipping it by default saves the ~60-120 s cost of a
  // full enumeration — inside consume(), each button + staticText
  // `.exists` / `.label` / `.identifier` call runs ~1-2 s, and a dev-menu
  // has 50+ elements.
  //
  // The SDK's default `app.system.drainPopups()` passes no include ⇒ scope
  // nil ⇒ includeAllWindows=false ⇒ the cheap SpringBoard scheme-confirm
  // path. Only an explicit
  // `app.system.drainPopups({include:'all-windows'})` opts into the
  // expensive sense.
  if includeAllWindows {
    let allWindows = app.windows.allElementsBoundByIndex
    for (i, w) in allWindows.enumerated() {
      if i == 0 { continue }
      if w.keyboards.firstMatch.exists { continue }
      consume(w, fallbackType: "window", source: bundleId)
    }
  }
  return out + collectBanners()
}

private func appendPopup(
  _ container: XCUIElement, fallbackType: String, source: String,
  consumeMaxButtons: Int, consumeMaxStaticTexts: Int, out: inout [SystemPopupsRoute.Popup]
) {
  // Snapshot-based enumeration: one `container.snapshot()` grabs the
  // whole subtree, and everything after that is a pure in-memory walk of
  // dictionaryRepresentation, reading each button/staticText's
  // label/identifier/userTestingAttributes plus the container's own
  // elementType/identifier.
  //
  // Root cause this avoids: while a modal alert is up, EVERY live
  // XCUITest element-property access (.label / .exists / .identifier /
  // .elementType / a predicate query) triggers a full a11y snapshot
  // costing ~1.2 s. A per-element walk therefore costs N × 1.2 s for one
  // container, blows past FlyingFox's 15 s socket timeout, and hangs the
  // runner's main thread. Reading only matched elements is not enough
  // either — a live `.label` / `.exists` on each match is still a
  // per-element access.
  //
  // So: exactly ONE live access per container. The snapshot doubles as
  // the existence check — a failing `try?` means the container vanished,
  // so return — which is why there is no `guard container.exists` here.
  // Everything else is memory, making per-container cost independent of
  // the element count N.
  guard let snap = try? container.snapshot() else { return }
  let dict = snap.dictionaryRepresentation
  func dictVal(_ k: String) -> Any? { dict[XCUIElement.AttributeName(rawValue: k)] }

  var buttonNodes: [(label: String, id: String, frame: CGRect)] = []
  var textLabels: [String] = []
  collectPopupNodes(dict, buttons: &buttonNodes, texts: &textLabels)

  // Role classification. `userTestingAttributes` is NOT present in
  // `XCUIElementSnapshot.dictionaryRepresentation` (measured: it never
  // appears), so it can only be obtained via a live predicate query.
  //
  // Done for SpringBoard native alerts only: their a11y tree is simple,
  // so 2 container-level attribute queries are fast — as opposed to 2N
  // per-button ones — and do not trip the hang. In-app RN modals are
  // SKIPPED: RN buttons never set userTestingAttributes (a live query
  // against them always classifies "default" anyway, so there is nothing
  // to gain), and their slow live-element access is exactly the hang
  // root cause the single-snapshot path above eliminates.
  var cancelLabels: Set<String> = []
  var destructiveLabels: Set<String> = []
  if source == smixSystemUIBundle() {
    let cancelPred = NSPredicate(format: "userTestingAttributes CONTAINS %@", "cancel-button")
    let destructivePred = NSPredicate(format: "userTestingAttributes CONTAINS %@", "destructive")
    cancelLabels = Set(
      container.buttons.matching(cancelPred).allElementsBoundByAccessibilityElement
        .compactMap { $0.exists ? $0.label : nil })
    destructiveLabels = Set(
      container.buttons.matching(destructivePred).allElementsBoundByAccessibilityElement
        .compactMap { $0.exists ? $0.label : nil })
  }

  var buttons: [SystemPopupsRoute.PopupButton] = []
  var cancelCount = 0
  var defaultCount = 0
  for (i, bn) in buttonNodes.enumerated() {
    if buttons.count >= consumeMaxButtons { break }
    let label = bn.label
    let role = classifyPopupButtonRole(
      label: label, cancelLabels: cancelLabels, destructiveLabels: destructiveLabels)
    if role == "cancel" { cancelCount += 1 }
    if role == "default" { defaultCount += 1 }
    let id = bn.id.isEmpty ? "b-\(i)" : bn.id
    let dangerous = role == "destructive" || isLabelDangerousSpringBoard(label)
    buttons.append(
      SystemPopupsRoute.PopupButton(
        id: id, label: label, role: role,
        dangerous: dangerous,
        outcomeHint: nil
      )
    )
  }
  // Read the container's elementType from the dict root, avoiding a live
  // `container.elementType` access. XCUIElement.ElementType raw values:
  // alert=7, sheet=5, dialog=8, popover=18.
  let etRaw = (dictVal("elementType") as? Int) ?? 0
  let isAlert = etRaw == 7
  // Scheme-confirm pattern: a SpringBoard 2-button alert with exactly
  // one cancel + at least one default. Mark the affirmative button(s)
  // with outcomeHint = "scheme-confirm-affirm" — locale-invariant
  // decision aid. The hint is SpringBoard-specific (the system
  // "Open in 'X'?" deeplink confirm); in-app modals do not get an
  // auto-hint — the upper layer decides which button to press.
  let isSpringboard = source == smixSystemUIBundle()
  let schemeConfirm =
    isSpringboard && isAlert && cancelCount == 1 && defaultCount >= 1
    && buttons.count == 2
  if schemeConfirm {
    buttons = buttons.map { b in
      if b.role == "default" {
        return SystemPopupsRoute.PopupButton(
          id: b.id, label: b.label, role: b.role,
          dangerous: b.dangerous,
          outcomeHint: "scheme-confirm-affirm"
        )
      }
      return b
    }
  }
  var title = ""
  var body = ""
  for (i, s) in textLabels.prefix(consumeMaxStaticTexts).enumerated() {
    if i == 0 { title = s } else {
      if !body.isEmpty { body += "\n" }
      body += s
    }
  }
  let rawId = (dictVal("identifier") as? String) ?? ""
  let id = rawId.isEmpty ? "popup-\(out.count)" : rawId
  let typeName: String
  switch etRaw {
  case 7: typeName = "alert"
  case 5: typeName = "sheet"
  case 8: typeName = "dialog"
  case 18: typeName = "popover"
  default: typeName = fallbackType
  }
  out.append(
    SystemPopupsRoute.Popup(
      id: id,
      type: typeName,
      source: source,
      title: title,
      body: body,
      buttons: buttons
    )
  )
}

// The act side of system-popup handling. Walks the same SpringBoard /
// bound-app scan
// order `collectSystemPopups` uses (alerts → sheets → bound-app
// alerts/sheets/dialogs/popovers), matches popup by id derivation
// `popup-N` (global out-count) ⇋ container.identifier, then matches
// button by id derivation `b-N` (intra-popup index) ⇋ b.identifier.
// On match, taps via SmixEventRecord + SmixRunnerDaemonProxy.shared
// .synthesize (the daemonProxySynthesize dlsym chain — private symbols
// are reached via dlsym, never hard-linked) at the matched button's
// frame center. Returns .found
// when synthesize completes; .notFound when popup id, button id, or
// synthesize dispatch failed. Does NOT walk includeAllWindows windows —
// the action route is element-level by id, scope was decided at the
// sense path.
func findAndTapSystemPopupButton(
  app: XCUIApplication, bundleId: String,
  popupId: String, buttonId: String
) -> SmixRunnerServer.SystemPopupActionOutcome {
  if let banner = tapBanner(popupId: popupId) { return banner }
  #if !os(iOS)
    if let headset = smixHeadsetSystemAlertAction(popupId: popupId, buttonId: buttonId) { return headset }
  #endif
  let springboard = smixSystemUI()
  var popupIdx = 0
  // an app in the background is not asked: each query on it waits 30 s
  let appInFront = app.state == .runningForeground
  let scanSets: [XCUIElementQuery] =
    [springboard.alerts, springboard.sheets]
    + (appInFront ? [app.alerts, app.sheets, app.dialogs, app.popovers] : [])
  for query in scanSets {
    for el in query.allElementsBoundByAccessibilityElement {
      // Snapshot-based: one `el.snapshot()` grabs the container subtree,
      // then identifier + button (id, frame) are read from
      // dictionaryRepresentation in memory, eliminating per-element live
      // `.exists` / `.identifier` / `.frame` access. While a modal is up
      // each live access triggers a ~1.2 s full a11y snapshot, and
      // per-element accumulation hits FlyingFox's 15 s socket timeout —
      // the same hang already fixed in collectSystemPopups.
      //
      // `snapshot()` doubles as the existence check: a failing `try?`
      // means the container vanished. popupIdx still increments in that
      // case, to keep the popup-N id derivation aligned with enumerate's
      // out-count.
      guard let snap = try? el.snapshot() else {
        popupIdx += 1
        continue
      }
      let dict = snap.dictionaryRepresentation
      let rawId = (dict[XCUIElement.AttributeName(rawValue: "identifier")] as? String) ?? ""
      let elId = rawId.isEmpty ? "popup-\(popupIdx)" : rawId
      if elId == popupId {
        var buttonNodes: [(label: String, id: String, frame: CGRect)] = []
        var textLabels: [String] = []
        collectPopupNodes(dict, buttons: &buttonNodes, texts: &textLabels)
        for (i, bn) in buttonNodes.enumerated() {
          let bId = bn.id.isEmpty ? "b-\(i)" : bn.id
          if bId == buttonId {
            let center = CGPoint(x: bn.frame.midX, y: bn.frame.midY)
            return tapThroughDaemon(at: center, layoutOf: appInFront ? app : springboard)
          }
        }
        return .notFound
      }
      popupIdx += 1
    }
  }
  return .notFound
}

/// Recursively walk `XCUIElementSnapshot.dictionaryRepresentation` in
/// memory, collecting every button (label / identifier) and staticText
/// (label) in a popup container's subtree.
///
/// This replaces per-element live `.label` / `.exists` / `.identifier`
/// access: while a modal alert is up each of those costs ~1.2 s, so N
/// elements accumulate past FlyingFox's 15 s socket timeout and hang the
/// runner's main thread. After a single `container.snapshot()` everything
/// here is memory, making the cost independent of the element count N.
///
/// Note that dictionaryRepresentation does NOT expose
/// userTestingAttributes (measured: absent; the dict carries only
/// displayID / elementType / enabled / frame / identifier / label / title
/// / hasFocus / selected / sizeClass / windowContextID). Role
/// classification (cancel / destructive) is therefore not collected here —
/// collectSystemPopups fills it in via a live predicate query, and only
/// for SpringBoard native alerts.
///
/// XCUIElement.ElementType raw values: button=9, staticText=48 — the same
/// enum numbering space as the alert=7 / sheet=5 / dialog=8 / popover=18
/// values used in collectSystemPopups' inline switch.
private func collectPopupNodes(
  _ node: [XCUIElement.AttributeName: Any],
  buttons: inout [(label: String, id: String, frame: CGRect)],
  texts: inout [String]
) {
  func val(_ k: String) -> Any? { node[XCUIElement.AttributeName(rawValue: k)] }
  let etRaw = (val("elementType") as? Int) ?? 0
  let label = (val("label") as? String) ?? ""
  if etRaw == 9 {
    let id = (val("identifier") as? String) ?? ""
    let frame = frameFromDictValue(val("frame"))
    buttons.append((label: label, id: id, frame: frame))
  } else if etRaw == 48 {
    texts.append(label)
  }
  if let kids = val("children") as? [[XCUIElement.AttributeName: Any]] {
    for k in kids { collectPopupNodes(k, buttons: &buttons, texts: &texts) }
  }
}
