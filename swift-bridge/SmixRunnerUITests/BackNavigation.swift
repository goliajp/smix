import XCTest
import SmixRunnerCore

struct BackNavigation {
  let app: XCUIApplication

  func run() -> SmixRunnerServer.BackOutcome {
    // Multi-strategy back-nav fallback chain, mirroring the pattern
    // the keyboard-dismiss path uses.
    // Strategy 1: navigationBars.firstMatch — i18n-safe positional
    //   path; works for nav-stack screens.
    // Strategy 2: swipeRight from the left edge — the iOS
    //   interactive pop gesture; works for RN react-navigation
    //   Modal screens off the nav stack when the modal has
    //   `gestureEnabled: true`.
    // Written inside the closure and read after it, because
    // `smixGuarded` yields only the enum — and the enum is exactly
    // what has too few words.
    //
    // Written on EVERY path, not only on give-up. It carried the
    // give-up path first, and then a green run could not say which
    // strategy had carried it: a fix and a lucky ordinary tap read
    // identically. "Which rung took the weight" is a question about
    // successes.
    nonisolated(unsafe) var gaveUpSaw: String? = nil
    let outcome: BackRoute.SettledBy? = smixGuarded("back") {
      attempt(&gaveUpSaw)
    }
    guard let outcome, outcome != .gaveUp else {
      return SmixRunnerServer.BackOutcome(
        ok: false,
        settledBy: outcome ?? .gaveUp,
        saw: gaveUpSaw
      )
    }
    return SmixRunnerServer.BackOutcome(
      ok: true,
      settledBy: outcome,
      saw: gaveUpSaw
    )
  }

  private func attempt(_ gaveUpSaw: inout String?) -> BackRoute.SettledBy {
    // The navigation bar's identifier is the screen title, so a
    // change in it IS the "did navigate" signal. Both strategies
    // watch it instead of sleeping a fixed 0.5s and reporting
    // success unconditionally: measured on Settings, navigation
    // lands ~100ms after the tap returns, so the fixed sleep was a
    // ~5x overpay AND told the caller nothing about whether the
    // screen actually changed. Same shape as the scroll settle
    // poll below.
    let navBars = app.navigationBars
    let beforeTitle = (try? navBars.firstMatch.snapshot())?.identifier


    // Strategy 1: navigation bar back button
    //
    // Whether this strategy ran at all is half the diagnosis and
    // the refusal never carried it: a screen whose back button
    // was not there when it was looked for, and a screen where it
    // was tapped and nothing moved, both came back as the single
    // word `gaveUp`.
    var trail: [String] = []
    let firstButton = navBars.buttons.firstMatch
    let hadButton = firstButton.exists
    // WHICH button, not just whether there was one.
    //
    // `firstMatch` is positional rather than label-based — that is
    // deliberate, it is what makes this work in any language. It
    // also means the first button need not be the back button, and
    // then this taps something else and nothing moves. The trail
    // said `button=yes` about a tap that changed nothing on CI,
    // twice, with the title unmoved for the full budget and the
    // bar never once absent; "a button was there" cannot tell that
    // apart from "the wrong button was there".
    let buttonName = hadButton
      ? ((try? firstButton.snapshot())
          .map { "\($0.identifier)/\($0.label)" } ?? "unreadable")
      : "-"
    // Hittable at the moment of the tap.
    //
    // The trail now says the right button was tapped —
    // identifier BackButton, label carrying the previous screen's
    // title — and that nothing moved for the full budget on
    // either strategy, while the retry of the same flow passed.
    // What separates "the tap landed and was ignored" from "the
    // tap went at a button that was not yet interactive" is
    // whether it was hittable, and that is one read on a path
    // taken once per back.
    let wasHittable = hadButton && firstButton.isHittable
    trail.append(
      "button=\(hadButton ? "yes" : "no")(\(buttonName)) "
        + "hittable=\(wasHittable)"
    )
    if hadButton {
      smixActivate(firstButton)
      let (landed, why, seen) = navigated(from: beforeTitle)
      trail.append("afterTap[\(seen)]")
      if landed {
        gaveUpSaw = trail.joined(separator: " ")
        return why
      }
    }
    // Strategy 1b: the same button, tapped the way /tap taps.
    //
    // `XCUIElement.tap()` dispatches through Apple's gesture
    // recognizer chain, and this repository has measured that
    // chain failing to reach handlers that a raw IOKit touch
    // does — it is why /tap carries a daemonProxySynthesize mode
    // at all. `back` never got it.
    //
    // What made this the next thing to try rather than a guess:
    // on the runner's iOS 26.2, the trail reported the right
    // button (identifier BackButton, label carrying the previous
    // screen's title), hittable, tapped, and the title unmoved
    // for the full budget — while the same flow passed on retry.
    // A hittable correct button that a tap does not move is the
    // shape that mode exists for.
    if hadButton, let frame = (try? firstButton.snapshot())?.frame {
      let center = CGPoint(
        x: frame.origin.x + frame.size.width / 2,
        y: frame.origin.y + frame.size.height / 2
      )
      let delivery = smixDelivery(of: center, layout: smixLayout(of: app))
      if let record = SmixEventRecord(orientation: delivery.orientation, displayID: delivery.displayID),
         record.addPointerTouchEvent(at: delivery.point) {
        let sema = DispatchSemaphore(value: 0)
        var synthesized = false
        Task {
          do {
            try await SmixRunnerDaemonProxy.shared.synthesize(record: record)
            synthesized = true
          } catch {
            FileHandle.standardError.write(
              Data("smix-runner: back synthesize error: \(error)\n".utf8))
          }
          sema.signal()
        }
        _ = sema.wait(timeout: .now() + 5)
        trail.append("synth=\(synthesized)")
        if synthesized {
          let (landed, why, seen) = navigated(from: beforeTitle)
          trail.append("afterSynth[\(seen)]")
          if landed {
            gaveUpSaw = trail.joined(separator: " ")
            return why
          }
        }
      }
    }
    // Strategy 2: iOS interactive pop gesture (swipe right from left
    // edge). RN screens with `gestureEnabled:true` (default for stack
    // navigator screens, including Modal-presented screens) accept it.
    // On a television, back is the remote's Menu button.
    #if os(tvOS)
    XCUIRemote.shared.press(.menu)
    #else
    let leftEdge = app.coordinate(withNormalizedOffset: CGVector(dx: 0.01, dy: 0.5))
    let rightTarget = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
    leftEdge.press(forDuration: 0.1, thenDragTo: rightTarget)
    #endif
    let (landed, why, seen) = navigated(from: beforeTitle)
    trail.append("afterGesture[\(seen)]")
    if landed {
      gaveUpSaw = trail.joined(separator: " ")
      return why
    }
    // Strategy 2b: the same gesture, dispatched the way /swipe
    // dispatches.
    //
    // The synthesized touch was added for the tap and gated on a
    // back button existing — so on a screen with no back button
    // in the bar it never ran, and the whole of `back` was one
    // XCUIElement gesture with no second chance. The corpus said
    // so within a day: nav-general-and-back went red with
    // `button=no` and a gesture that did not move the title, and
    // passed on retry with the identical trail. A screen that
    // needs a second attempt of the same gesture is a screen
    // whose first attempt went through a chain that dropped it.
    //
    // Same mechanism as strategy 1b, one path over: XCUIElement
    // gestures go through Apple's recognizer chain, and a raw
    // IOKit drag does not.
    if let record = SmixEventRecord(orientation: .portrait, displayID: smixLayout(of: app).displayID) {
      let frame = smixAppFrame(app)
      let from = CGPoint(x: frame.origin.x + frame.size.width * 0.01,
                         y: frame.origin.y + frame.size.height * 0.5)
      let to = CGPoint(x: frame.origin.x + frame.size.width * 0.6,
                       y: frame.origin.y + frame.size.height * 0.5)
      if record.addPointerSwipeEvent(from: from, to: to, duration: 0.25) {
        let sema = DispatchSemaphore(value: 0)
        var synthesized = false
        Task {
          do {
            try await SmixRunnerDaemonProxy.shared.synthesize(record: record)
            synthesized = true
          } catch {
            FileHandle.standardError.write(
              Data("smix-runner: back synth-swipe error: \(error)\n".utf8))
          }
          sema.signal()
        }
        _ = sema.wait(timeout: .now() + 5)
        trail.append("synthSwipe=\(synthesized)")
        if synthesized {
          let (landed, why, seen) = navigated(from: beforeTitle)
          trail.append("afterSynthSwipe[\(seen)]")
          if landed {
            gaveUpSaw = trail.joined(separator: " ")
            return why
          }
        }
      }
    }
    // Neither strategy moved the screen. A refusal reaches the
    // caller, which is the honest answer — the old code returned
    // true here without looking.
    gaveUpSaw = trail.joined(separator: " ")
    return .gaveUp
  }

  // A screen with no navigation bar offers no identity to watch,
  // so that case keeps the old fixed settle and the old
  // optimistic answer rather than inventing a signal. When there
  // IS a bar, only an observed change counts: a snapshot that
  // throws mid-gesture means "no reading", not "navigated" — an
  // earlier version of this returned true on the throw and so
  // reported success on a root screen with nowhere to go.
  // The decision lives in `NavigationSettle`; this only takes
  // readings. `if !bar.exists { return true }` used to be here,
  // and a pop animation's one unfindable frame read as arrival —
  // `back` returned before landing and the assertion after it
  // saw the screen being left behind. One flake in ten corpus
  // runs, on nav-accessibility-and-back.
  // Reports WHICH branch decided, because the boolean alone was
  // wrong once in ten corpus runs and a fix made from reading
  // the source did not change the rate. The next change attacks
  // the branch the data names.
  //
  // The third return is what the last look produced. Nothing
  // reads it on the paths that land; it exists for the one that
  // does not, where `gaveUp` reports a spent budget and no
  // observation at all.
  func navigated(from previous: String?)
    -> (Bool, BackRoute.SettledBy, String)
  {
    var settle = NavigationSettle(before: previous)
    var sawAbsence = false
    var lastTitle: String? = nil
    var absences = 0
    func record() -> String {
      "before=\(previous ?? "<none>") "
        + "last=\(lastTitle ?? "<none>") absences=\(absences)"
    }
    // 50ms, and slowing it down was tried and measured.
    //
    // Each look costs an accessibility round trip into the app
    // under test, and this transition is sensitive to being
    // watched: adding ONE more query per poll took the flow
    // from 2 flakes in 20 runs to failing in 28 of 30. The
    // obvious reading — look less often — is wrong too. At
    // 250ms only 1 of 11 runs came back clean, against 10 of 10
    // here. Whatever the mechanism is, it is not "observation
    // pressure" in a way that a slower cadence relieves.
    let budget = PollBudget(limit: 2.0)
    while true {
      Thread.sleep(forTimeInterval: 0.05)
      let began = budget.look()
      let bar = app.navigationBars.firstMatch
      let reading: NavigationSettle.Reading
      if !bar.exists {
        reading = .absent
        sawAbsence = true
        absences += 1
      } else if let now = (try? bar.snapshot())?.identifier {
        lastTitle = now
        absences = 0
        // NOT asking whether the departing bar is still there.
        //
        // That query — `app.navigationBars[previous].exists`,
        // one more accessibility round trip per 50ms poll —
        // was added to answer exactly the right question and
        // measured a disaster: the flow went from 2 flakes in
        // 20 runs to failing in 28 of 30. Removing only the
        // DECISION that used it left the rate at 8 in 10, so
        // the criterion was innocent and the extra look was
        // not. Observing the transition more closely is what
        // broke it.
        //
        // The field stays in the reading because the next
        // attempt has to come from a cheaper view, not from
        // pretending the question is uninteresting.
        reading = .title(now, departingStillPresent: false)
      } else {
        reading = .unreadable
      }
      switch settle.observe(reading) {
      case .arrived:
        return (
          true, sawAbsence ? .sustainedAbsence : .titleChanged, record()
        )
      case .noIdentity:
        // Nothing to watch. Keep the old fixed settle and the
        // old optimistic answer rather than inventing a signal —
        // and say so, so the correlation is visible.
        Thread.sleep(forTimeInterval: 0.5)
        return (true, .noIdentity, record())
      case .notYet:
        if budget.spent(by: began) { return (false, .gaveUp, record()) }
      }
    }
  }
}
