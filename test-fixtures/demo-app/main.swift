// The app smix's own end-to-end tests drive.
//
// It is a test asset, not an example: the repo deliberately does not ship
// a runnable sample app, and this one exists so the standalone loop can
// exercise `sim install` — which drives nothing if the tests only ever
// point at an app Apple already put on the device.
//
// Two screens. The first has a field to type into, a control to act on
// and a label to assert against; below them a list long enough that its
// far rows are off screen at launch, a row to long-press, and a link
// into a detail screen reached through a NavigationStack.
//
// The list and the detail screen exist because twenty of the
// twenty-one corpus flows drive the system Settings app, whose row
// identifiers change with the iOS version and the device model. Those
// flows cannot run on a CI machine and mean anything. The portable
// counterparts drive this instead — same structure, a subject that
// travels.
import SwiftUI
import UIKit
import UserNotifications

// Forty rows, not four.
//
// A scroll flow whose target is already visible passes on a device that
// never scrolled — it looks like coverage and is not. Forty is well past
// a screenful on every simulator size, so `fixture-row-39` is reachable
// only by scrolling, and stays that way if the fixture is later run on a
// larger device.
let fixtureRowCount = 40

final class AppDelegate: NSObject, UIApplicationDelegate {
  func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil
  ) -> Bool {
    // before launch finishes, so a tapped notification that launches the
    // app is delivered too
    UNUserNotificationCenter.current().delegate = PushReceiver.shared
    return true
  }
}

// The window belongs to a scene: iOS 27 stops an app at launch that still
// makes its window in the app delegate. The class name is fixed so the
// Info.plist written by the build script can name it without a module.
@objc(SceneDelegate)
final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
  var window: UIWindow?

  func scene(
    _ scene: UIScene,
    willConnectTo session: UISceneSession,
    options connectionOptions: UIScene.ConnectionOptions
  ) {
    guard let windowScene = scene as? UIWindowScene else { return }
    let window = UIWindow(windowScene: windowScene)
    let root = screenAsked(by: CommandLine.arguments)
      ?? UIHostingController(rootView: ContentView())
    window.rootViewController = root
    window.makeKeyAndVisible()
    self.window = window
    LandscapeStage.presenter = root
  }
}

// UIApplicationMain rather than SwiftUI's @main: this is compiled as a
// loose file with swiftc, not as a target with a generated entry point.
UIApplicationMain(
  CommandLine.argc,
  CommandLine.unsafeArgv,
  nil,
  NSStringFromClass(AppDelegate.self)
)
