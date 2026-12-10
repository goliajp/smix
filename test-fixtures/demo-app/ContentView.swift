import SwiftUI
import UserNotifications

struct ContentView: View {
  @State private var typed = ""
  @State private var submitted = ""
  @State private var longPressed = false
  // Counts, not flags: a gesture delivered twice and one delivered once
  // read the same as a flag, and a double tap that arrived as two single
  // taps must not count at all.
  @State private var longPresses = 0
  @State private var doubleTaps = 0
  @ObservedObject private var uikitAlert = UIKitAlertStage.shared
  // A modal, to answer the question Compose answered badly: does SwiftUI
  // keep an identifier on a control inside an alert, or does the modal
  // cost it the way `testTagsAsResourceId` does on Android?
  @State private var alertShown = false
  // What the alert's confirm has actually received. A confirmed alert and
  // a dismissed one are both gone, so "the alert went away" says nothing;
  // this count is the app's own reading of whether the button was pressed.
  @State private var alertConfirmed = 0
  // Presses the icon-only button received.
  @State private var iconPauses = 0
  @State private var scrollShown = false
  @State private var signInShown = false
  // What the system says about this app's notifications, read back after
  // the prompt is answered: the popup belongs to SpringBoard, so whether a
  // button on it was pressed is known only from here.
  @State private var notifications = "unasked"
  @StateObject private var ask = NotificationAsk()

  private func readNotifications() {
    UNUserNotificationCenter.current().getNotificationSettings { settings in
      let said: String
      switch settings.authorizationStatus {
      case .authorized: said = "allowed"
      case .denied: said = "denied"
      case .notDetermined: said = "unasked"
      default: said = "other"
      }
      DispatchQueue.main.async { notifications = said }
    }
  }

  var body: some View {
    // NavigationStack, and the back button it provides, rather than a
    // bespoke close control: the Settings flows come back through the
    // navigation bar's button, and a counterpart that used something
    // else would exercise a different path and answer a different
    // question.
    NavigationStack {
      // Named so a swipe can be aimed inside it. `swipe: { over: ... }`
      // takes shares of an element's box, and a box needs an element
      // that can be addressed — which is the whole difference between
      // that form and measuring the screen.
      List {
        Section {
          // The ask's own count beside the headline, in smaller type than
          // it: the row does not grow and no row below moves.
          HStack {
            Text("smix fixture").font(.headline)
            Spacer()
            Text(ask.said).font(.caption).lineLimit(1).accessibilityIdentifier("fixture-ask-count")
          }

          TextField("type here", text: $typed)
            .textFieldStyle(.roundedBorder)
            .accessibilityIdentifier("fixture-input")

          Button("Submit") { submitted = typed }
            .accessibilityIdentifier("fixture-submit")

          // One row with the alert above, so no row below moves.
          HStack {
            Button("Open alert") { alertShown = true }
              .buttonStyle(.borderless)
              .accessibilityIdentifier("fixture-open-alert")
            Spacer()
            Button("UIKit alert") { UIKitAlertStage.shared.present() }
              .buttonStyle(.borderless)
              .accessibilityIdentifier("fixture-open-uikit-alert")
            Text("deleted \(uikitAlert.deleted)")
              .accessibilityIdentifier("fixture-uikit-alert-count")
            // In this row rather than one of its own, for the same reason
            // as "Open scroll" below: rows are what the corpus counts.
            Button("Sign in") { signInShown = true }
              .buttonStyle(.borderless)
              .accessibilityIdentifier("fixture-open-signin")
          }

          // Empty until Submit is pressed, so an assertion on it
          // distinguishes "the tap landed" from "the field merely holds
          // text".
          Text(submitted.isEmpty ? "nothing submitted" : submitted)
            .accessibilityIdentifier("fixture-result")
            .alert("An alert", isPresented: $alertShown) {
              Button("Delete", role: .destructive) {
                alertConfirmed += 1
                alertShown = false
              }
                .accessibilityIdentifier("fixture-alert-confirm")
              Button("Cancel", role: .cancel) { alertShown = false }
                .accessibilityIdentifier("fixture-alert-cancel")
            } message: {
              Text("hosted by the system")
            }

          // Same row as the count above rather than a row of its own: the
          // list's row positions are the subject of a scroll check, and one
          // more row moves where the screen's bottom edge falls.
          HStack {
            Text("confirmed \(alertConfirmed)")
              .accessibilityIdentifier("fixture-alert-count")
            Spacer()
            // A control with no words and no identifier: its only name is
            // the accessibility label, as an icon-only button's is. Counts
            // the presses it received, which is what a check reads.
            Text("pauses \(iconPauses)")
              .accessibilityIdentifier("fixture-icon-count")
            Button { iconPauses += 1 } label: { Image(systemName: "pause.fill") }
              .buttonStyle(.borderless)
              .accessibilityLabel("Pause")
            // The way into C5's scroll screen, in a row that already
            // exists: one more row would move where the main list's
            // bottom edge falls under the corpus flows that scroll it.
            Button("Open scroll") { scrollShown = true }
              .buttonStyle(.borderless)
              .accessibilityIdentifier("fixture-open-scroll")
          }

          NavigationLink("Open detail") { DetailView() }
            .accessibilityIdentifier("fixture-detail-link")

          // In an existing row: one more row moves where the main list's
          // bottom edge falls under the corpus flows that scroll it.
          HStack {
            Button("Open landscape") { LandscapeStage.present(landscape: true) }
              .buttonStyle(.borderless)
              .accessibilityIdentifier("landscape-enter")
            Spacer()
            Button("Ask notifications") { ask.ask { readNotifications() } }
            .buttonStyle(.borderless)
            .accessibilityIdentifier("fixture-ask-notifications")
            Text("notifications \(notifications)")
              .accessibilityIdentifier("fixture-notifications")
          }
          .onAppear { readNotifications() }

          Button("Open rotating") { RotatingStage.present() }
            .accessibilityIdentifier("rotating-enter")
          Button("Open portrait counter") { LandscapeStage.present(landscape: false) }
            .accessibilityIdentifier("portrait-enter")

          // Its label changes on the gesture, so the assertion is about
          // the long press having happened rather than about the row
          // still existing.
          HStack {
            Text(longPressed ? "long pressed" : "hold me")
              .accessibilityIdentifier("fixture-longpress")
              .onLongPressGesture {
                longPressed = true
                longPresses += 1
              }
            Text("held \(longPresses)")
              .accessibilityIdentifier("fixture-longpress-count")
            Spacer()
            // Its own count is its label, so the check reads the target.
            Text("double taps \(doubleTaps)")
              .padding(8)
              .background(Color.green.opacity(0.2))
              .accessibilityIdentifier("fixture-doubletap")
              .onTapGesture(count: 2) { doubleTaps += 1 }
          }
        }

        Section {
          ForEach(0..<fixtureRowCount, id: \.self) { i in
            Text("Row \(i)")
              .accessibilityIdentifier("fixture-row-\(i)")
          }
        }
      }
      .accessibilityIdentifier("fixture-list")
      .navigationTitle("smix fixture")
      .navigationDestination(isPresented: $scrollShown) { ScrollStageView() }
      .navigationDestination(isPresented: $signInShown) { SignInFormView() }
    }
  }
}

struct DetailView: View {
  // Whether the anchor below has been pushed down. `rememberBounds` /
  // `assertBoundsUnchanged` need a control that can be made to move by a
  // known amount and one press that moves nothing, so "moved" and "did
  // not move" are both there to be judged. Here rather than on the main
  // list, whose rows other checks measure.
  @State private var anchorShifted = false

  var body: some View {
    VStack(spacing: 16) {
      Text("Detail").font(.headline)
      // Something on the destination to assert. Without it, arriving and
      // not arriving look identical from a flow's point of view.
      Text("you are on the detail screen")
        .accessibilityIdentifier("fixture-detail")
      // A spacer above it rather than padding on it: padding belongs to
      // the element's own frame, so the frame would grow while its corner
      // stayed put. Both sit in a fixed-height, top-aligned box: the outer
      // stack is centred on the screen, and a spacer growing inside it
      // would push everything above up by half and the anchor down by the
      // other half — measured, 4 points instead of 8. In the box the
      // anchor, and only the anchor, moves by exactly the 8 points a
      // consumer's tour buttons were built not to cause.
      VStack(spacing: 0) {
        Color.clear.frame(height: anchorShifted ? 8 : 0)
        Text("anchor")
          .accessibilityIdentifier("fixture-bounds-target")
      }
      .frame(height: 44, alignment: .top)
      HStack {
        Button("Move") { anchorShifted = true }
          .accessibilityIdentifier("fixture-bounds-move")
        Button("Stay") {}
          .accessibilityIdentifier("fixture-bounds-stay")
      }
      // A screen of its own rather than more rows here or on the main
      // list, whose positions other checks measure.
      NavigationLink("Open watch") { WatchView() }
        .accessibilityIdentifier("fixture-watch-link")
    }
    .navigationTitle("Detail")
  }
}

// The subjects `neverVisible` and a disappearing control are judged on.
//
// `Flash`: the press returns, then a loading overlay stands over the
// screen for 400 ms and goes, as a consumer's alert row does. `Quiet`
// takes as long and shows nothing — the control. Both end showing `done`.
// `Reveal` shows a button that removes itself after three seconds and
// counts the presses it got and when, on the app's own clock.
struct WatchView: View {
  @State private var overlay = false
  @State private var done = false
  @State private var vanishing = false
  @State private var shownAt = Date()
  @State private var presses = 0
  @State private var latency = -1

  var body: some View {
    ZStack {
      VStack(spacing: 16) {
        Text("watch")
        Button("Flash") {
          DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
            overlay = true
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) {
              overlay = false
              done = true
            }
          }
        }
        .accessibilityIdentifier("watch-flash")
        Button("Quiet") {
          DispatchQueue.main.asyncAfter(deadline: .now() + 0.7) { done = true }
        }
        .accessibilityIdentifier("watch-quiet")
        if done {
          Text("done").accessibilityIdentifier("watch-done")
        }
        Button("Reveal") {
          vanishing = true
          shownAt = Date()
          DispatchQueue.main.asyncAfter(deadline: .now() + 3) { vanishing = false }
        }
        .accessibilityIdentifier("watch-reveal")
        if vanishing {
          Button("Tap me") {
            presses += 1
            latency = Int(Date().timeIntervalSince(shownAt) * 1000)
          }
          .accessibilityIdentifier("watch-vanishing")
        }
        Text("presses \(presses)").accessibilityIdentifier("watch-presses")
        Text("latency \(latency)").accessibilityIdentifier("watch-latency")
      }
      if overlay {
        Color.black.opacity(0.4)
          .ignoresSafeArea()
          .overlay(Text("loading").foregroundColor(.white).accessibilityIdentifier("watch-overlay"))
      }
    }
    .navigationTitle("Watch")
  }
}
