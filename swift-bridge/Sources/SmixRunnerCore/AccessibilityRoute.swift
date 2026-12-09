import FlyingFox
import Foundation

#if canImport(UIKit)
  import UIKit
#endif

// GET /accessibility → 200, and it touches nothing.
//
// What the device's accessibility settings are, as an app on it reads
// them: the runner is an app on the device, so it asks UIAccessibility the
// same questions the app under test would. A setting written to the
// preferences store can read one way there and another to an app that has
// not been told it changed, and this is the app's side.
public enum AccessibilityRoute {
  public static func response() async -> HTTPResponse {
    let state = await read()
    let body = (try? JSONSerialization.data(withJSONObject: state, options: [.sortedKeys])) ?? Data("{}".utf8)
    return HTTPResponse(statusCode: .ok, headers: [.contentType: "application/json"], body: body)
  }

  @MainActor
  static func read() -> [String: Any] {
    #if canImport(UIKit) && !os(watchOS)
      // a headset has no UIScreen to ask
      #if os(visionOS)
        let textSize = UIApplication.shared.preferredContentSizeCategory
      #else
        let textSize = UIScreen.main.traitCollection.preferredContentSizeCategory
      #endif
      return [
        "platform": "ios",
        "screenReader": UIAccessibility.isVoiceOverRunning,
        "switchControl": UIAccessibility.isSwitchControlRunning,
        "reduceMotion": UIAccessibility.isReduceMotionEnabled,
        "reduceTransparency": UIAccessibility.isReduceTransparencyEnabled,
        "boldText": UIAccessibility.isBoldTextEnabled,
        "increaseContrast": UIAccessibility.isDarkerSystemColorsEnabled,
        "textSize": textSize.rawValue,
      ]
    #else
      return ["platform": "ios"]
    #endif
  }
}
