import SwiftUI
import UIKit

/// The screen a launch argument opens instead of the main one, each its own
/// way in, so no row is added to the main list the corpus flows scroll. The
/// first argument listed here that was passed wins; nil opens the main screen.
func screenAsked(by arguments: [String]) -> UIViewController? {
  let screens: [(String, () -> UIViewController)] = [
    ("-tall-cards", { UIHostingController(rootView: TallCardsView()) }),
    ("-uikit-rows", { UIKitRowsController() }),
    ("-keyboard-focus", { KeyboardFocusController() }),
    ("-hardware-keys", { HardwareKeysController() }),
    ("-lines", { LinesController() }),
    ("-uikit-signin", { UIKitSignInController(tapsAway: false) }),
    ("-uikit-signin-taps-away", { UIKitSignInController(tapsAway: true) }),
    ("-pinch", { PinchController() }),
    ("-zoom", { ZoomController() }),
    ("-blink", { BlinkController() }),
    ("-dock", { DockController() }),
    ("-state", { UIHostingController(rootView: StateView()) }),
    ("-chips", { ChipsController() }),
    ("-live", { LiveController() }),
    ("-playing", { PlayingController() }),
    ("-push", { PushController() }),
    ("-profile", { ProfileController() }),
    ("-arrive", { ArriveController() }),
    ("-toast", { ToastController() }),
    ("-sheet-over-form", { UIHostingController(rootView: SheetOverFormView()) }),
    ("-sheet-same-ids", { SheetSameIdsController() }),
    ("-rewriting", { RewritingFieldsController() }),
    ("-no-focus-fields", { NoFocusFieldsController() }),
    ("-moving-form", { MovingFormController() }),
    ("-twin-fields", { TwinFieldsController() }),
    ("-long-area", { LongAreaController() }),
    ("-late", { LateController() }),
    ("-far", { FarController() }),
    ("-write-pref", { WritesAPrefController() }),
  ]
  return screens.first { arguments.contains($0.0) }.map { $0.1() }
}
