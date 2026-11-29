import FlyingFox
import Foundation

#if canImport(UIKit)
  import UIKit
#endif

// GET /coordinate-space → 200, and it touches nothing.
//
// The runner has always been able to say what is on screen and to put a
// touch on it, and never to say whether those two agree about where
// anything is. `/tree` reports the accessibility snapshot's geometry; a
// touch is placed by multiplying a normalised offset by
// `XCUIApplication.frame`; and the synthesised event carries an
// interface orientation that decides how the resulting point is read.
// Three numbers, in three places, with nothing that returns them
// together — so when a consumer's landscape taps were reported as
// landing inside a button that never fired, the disagreement could be
// argued about but not measured.
//
// This is the measurement. Sensing is a flat core capability, so it lives
// here beside `/tree` rather than inside whatever happens to need it.
public enum CoordinateSpaceRoute {
  /// Whether a point computed against `appFrame` is read, as delivered, in
  /// the space the snapshot describes. The tap route asks the same before
  /// each touch, so a host need not ask `/coordinate-space` first.
  public static func agree(
    appFrame: CGRect, snapshotRootFrame: CGRect, eventRecordOrientation: String,
    stampStrategy: String
  ) -> Bool {
    let sameShape =
      appFrame.size.width == snapshotRootFrame.size.width
      && appFrame.size.height == snapshotRootFrame.size.height
    let eventSpaceIsLandscape =
      eventRecordOrientation == "landscapeLeft" || eventRecordOrientation == "landscapeRight"
    let appSpaceIsLandscape = appFrame.size.width > appFrame.size.height

    // The question is whether the point as delivered is read in the
    // space it was computed for — not whether the stamp happens to
    // match the layout. One of the repairs keeps the stamp portrait on
    // purpose and rotates the point instead; judging it by the stamp
    // alone called a compensated delivery a mismatch, and the refusal
    // then blocked the very experiment meant to choose between the
    // repairs. Three identical rows, and none of them a measurement.
    let deliveryIsCompensated = stampStrategy == EventStampStrategy.convertPointToDeviceSpace.rawValue
    let readInTheRightSpace = deliveryIsCompensated || (eventSpaceIsLandscape == appSpaceIsLandscape)
    return sameShape && readInTheRightSpace
  }

  public static func body(
    appFrame: CGRect,
    snapshotRootFrame: CGRect,
    deviceOrientation: String,
    eventRecordOrientation: String,
    /// Which repair is in force. Reported because a strategy that never
    /// reached the runner and a strategy that did not help produce the
    /// same table row, and telling those apart afterwards is not
    /// possible.
    stampStrategy: String,
    nx: Double,
    ny: Double,
    resolvedPoint: CGPoint
  ) -> Data {
    // Stated, not left to the reader. Four numbers and two strings on
    // their own are something everybody reads their own hypothesis
    // into; a boolean is something a script can fail on.
    //
    // Agreement is both halves: the two frames describe the same
    // rectangle, and the space the synthesised event will be read in
    // has the same handedness as the space the point was computed in.
    // Either alone is enough to send a touch somewhere the snapshot
    // never said it would go.
    //
    // The second half is derived from the event's own stamp against the
    // app frame's shape, not from what the device reports. A simulator
    // that has never been rotated answers `unknown`, and comparing
    // against that called portrait — where every tap lands — a
    // disagreement. A predicate that fires where nothing is wrong
    // teaches its reader to ignore it.
    let agree = Self.agree(
      appFrame: appFrame, snapshotRootFrame: snapshotRootFrame,
      eventRecordOrientation: eventRecordOrientation, stampStrategy: stampStrategy)

    func rect(_ r: CGRect) -> String {
      #"{"x":\#(Double(r.origin.x)),"y":\#(Double(r.origin.y)),"#
        + #""w":\#(Double(r.size.width)),"h":\#(Double(r.size.height))}"#
    }

    let json =
      #"{"appFrame":\#(rect(appFrame)),"#
      + #""snapshotRootFrame":\#(rect(snapshotRootFrame)),"#
      + #""deviceOrientation":"\#(jsonEscape(deviceOrientation))","#
      + #""eventRecordOrientation":"\#(jsonEscape(eventRecordOrientation))","#
      + #""stampStrategy":"\#(jsonEscape(stampStrategy))","#
      + #""spacesAgree":\#(agree),"#
      + #""nx":\#(nx),"ny":\#(ny),"#
      + #""resolvedPoint":{"x":\#(Double(resolvedPoint.x)),"y":\#(Double(resolvedPoint.y))}}"#
    return Data(json.utf8)
  }

  private static func jsonEscape(_ s: String) -> String {
    s.replacingOccurrences(of: "\\", with: "\\\\")
      .replacingOccurrences(of: "\"", with: "\\\"")
  }

  public static func response(body: Data) -> HTTPResponse {
    HTTPResponse(
      statusCode: .ok,
      headers: [.contentType: "application/json"],
      body: body
    )
  }
}

extension CoordinateSpaceRoute {
  /// What the guard answers when the app cannot be reached at all.
  ///
  /// Not an empty 200 with zeroed frames: two 0×0 rectangles compare
  /// equal, so a route whose whole subject is whether two spaces agree
  /// would answer `spacesAgree: true` at the exact moment it knows
  /// nothing.
  public static func unavailable() -> HTTPResponse {
    HTTPResponse(
      statusCode: .serviceUnavailable,
      headers: [.contentType: "application/json"],
      body: Data(
        (#"{"ok":false,"error":"app_unavailable","#
          + #""hint":"the app under test could not be reached, so neither space could be read"}"#)
          .utf8)
    )
  }
}
