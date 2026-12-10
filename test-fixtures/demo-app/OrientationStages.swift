import SwiftUI
import UIKit

// A landscape-only screen, shaped like the one a consumer could not tap.
//
// Theirs is a `.fullScreen` controller with
// `supportedInterfaceOrientations = .landscapeRight`, and every touch
// into it — by identifier and by coordinate, six rotation mappings —
// left the screen byte-identical while smix reported the tap landing
// inside the button aimed at.
//
// Two targets, deliberately: `landscape-increment` is wide enough that
// missing it cannot be blamed on precision, and `landscape-exit` is
// 44×40 in the top-left corner, the size and place of the button they
// were actually after. If only the small one misses, that is a
// different fault from both missing.
final class LandscapeCounter: ObservableObject {
  @Published var value = 0
}

// One view, two orientations, so the portrait run is a control rather
// than a different experiment. Same hierarchy, same identifiers modulo
// the prefix, same presentation path — the only difference between the
// two is the orientation mask on the controller. If portrait moves
// pixels and landscape does not, orientation is the only thing it can
// be.
struct CounterView: View {
  let prefix: String
  @ObservedObject var counter: LandscapeCounter
  let onExit: () -> Void

  var body: some View {
    ZStack(alignment: .topLeading) {
      Color(white: 0.93).ignoresSafeArea()

      VStack(spacing: 24) {
        // The subject of the pixel comparison: its glyphs change on a
        // tap that arrives, and nothing else on this screen moves on
        // its own — no animation, no clock, no spinner — so a diff of
        // before and after has exactly one thing it can be reporting.
        Text("\(counter.value)")
          .font(.system(size: 96, weight: .bold, design: .monospaced))
          .accessibilityIdentifier("\(prefix)-counter")

        Button(action: { counter.value += 1 }) {
          Text("increment")
            .font(.title2)
            .frame(width: 280, height: 96)
            .background(Color.blue.opacity(0.25))
        }
        .accessibilityIdentifier("\(prefix)-increment")
      }
      .frame(maxWidth: .infinity, maxHeight: .infinity)

      Button(action: onExit) {
        Text("×")
          .font(.title3)
          .frame(width: 44, height: 40)
          .background(Color.red.opacity(0.3))
      }
      .accessibilityIdentifier("\(prefix)-exit")
      .padding(.leading, 64)
      .padding(.top, 4)
    }
  }
}

final class LandscapeHost: UIHostingController<CounterView> {
  override var supportedInterfaceOrientations: UIInterfaceOrientationMask { .landscapeRight }
  override var shouldAutorotate: Bool { true }
}

final class PortraitHost: UIHostingController<CounterView> {
  override var supportedInterfaceOrientations: UIInterfaceOrientationMask { .portrait }
  override var shouldAutorotate: Bool { true }
}

enum LandscapeStage {
  static let counter = LandscapeCounter()
  static weak var presenter: UIViewController?

  static func present(landscape: Bool) {
    guard let root = presenter else { return }
    counter.value = 0
    let prefix = landscape ? "landscape" : "portrait"
    let view = CounterView(
      prefix: prefix, counter: counter, onExit: { root.dismiss(animated: false) })
    let host: UIViewController =
      landscape ? LandscapeHost(rootView: view) : PortraitHost(rootView: view)
    host.modalPresentationStyle = .fullScreen
    // Unanimated on purpose: a screenshot taken during a presentation
    // transition differs from the one before it for reasons that have
    // nothing to do with whether a touch arrived.
    root.present(host, animated: false)
  }
}

// A screen that turns with the device, for the two landscape
// orientations: a frame only says the app is wide, not which way it was
// turned, so a tap converted from the frame alone lands mirrored in one
// of them. The target sits in the top-leading corner — a mirrored tap on
// a centred target still hits it — and the last touch the app received
// is shown in its own coordinates, so a miss says where it went.
final class RotatingProbe: ObservableObject {
  @Published var presses = 0
  @Published var lastTouch = "none"
  // Which way the device says it is turned, as the app reads it: the
  // frame is wide in both landscapes, and only this tells them apart.
  @Published var device = deviceFacing()
}

func deviceFacing() -> String {
  switch UIDevice.current.orientation {
  case .portrait: return "portrait"
  case .portraitUpsideDown: return "portraitUpsideDown"
  case .landscapeLeft: return "landscapeLeft"
  case .landscapeRight: return "landscapeRight"
  case .faceUp: return "faceUp"
  case .faceDown: return "faceDown"
  default: return "unknown"
  }
}

struct RotatingView: View {
  @ObservedObject var probe: RotatingProbe
  let onExit: () -> Void

  var body: some View {
    ZStack(alignment: .topLeading) {
      Color(white: 0.93).ignoresSafeArea()
      VStack(spacing: 12) {
        Text("presses \(probe.presses)").accessibilityIdentifier("rotating-presses")
        Text(probe.lastTouch).accessibilityIdentifier("rotating-last-touch")
        Text("device \(probe.device)").accessibilityIdentifier("rotating-device")
        Button("exit", action: onExit).accessibilityIdentifier("rotating-exit")
      }
      .frame(maxWidth: .infinity, maxHeight: .infinity)
      Button(action: { probe.presses += 1 }) {
        Text("press")
          .frame(width: 160, height: 64)
          .background(Color.blue.opacity(0.25))
      }
      .accessibilityIdentifier("rotating-press")
      .padding(.leading, 72)
      .padding(.top, 24)
    }
    .simultaneousGesture(
      SpatialTapGesture(coordinateSpace: .global).onEnded { tap in
        probe.lastTouch = "\(Int(tap.location.x)),\(Int(tap.location.y))"
      })
    .onReceive(NotificationCenter.default.publisher(for: UIDevice.orientationDidChangeNotification)) { _ in
      probe.device = deviceFacing()
    }
  }
}

final class RotatingHost: UIHostingController<RotatingView> {
  override var supportedInterfaceOrientations: UIInterfaceOrientationMask { .allButUpsideDown }
  override var shouldAutorotate: Bool { true }
}

enum RotatingStage {
  static let probe = RotatingProbe()

  static func present() {
    guard let root = LandscapeStage.presenter else { return }
    probe.presses = 0
    probe.lastTouch = "none"
    UIDevice.current.beginGeneratingDeviceOrientationNotifications()
    probe.device = deviceFacing()
    let host = RotatingHost(
      rootView: RotatingView(probe: probe, onExit: { root.dismiss(animated: false) }))
    host.modalPresentationStyle = .fullScreen
    root.present(host, animated: false)
  }
}

// A UIKit alert, the kind React Native's `Alert.alert` raises on iOS —
// not SwiftUI's `.alert`, which the alert above is. A consumer's confirm
// of exactly this kind was reported as tapped and not pressed; the
// wording, the button styles and their order are theirs, so a run here
// asks the same question their flow does.
final class UIKitAlertStage: ObservableObject {
  static let shared = UIKitAlertStage()
  /// Presses `Delete` received — the app's own reading.
  @Published var deleted = 0

  static let message =
    "You are about to remove all credentials from this device. This action cannot be undone."

  func present() {
    guard let root = LandscapeStage.presenter else { return }
    let alert = UIAlertController(
      title: "Clear cache", message: Self.message, preferredStyle: .alert)
    alert.addAction(UIAlertAction(title: "Cancel", style: .cancel))
    alert.addAction(
      UIAlertAction(title: "Delete", style: .destructive) { _ in self.deleted += 1 })
    root.present(alert, animated: true)
  }
}
