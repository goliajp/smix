import SmixRunnerCore
import UIKit
import XCTest

/// What `/coordinate-space` answers, from what a route has already read:
/// the app's frame, the snapshot's root frame and the layout the touch is
/// stamped from. On the main thread, as the orientation reads need.
func smixSpaceAnswer(
  appFrame: CGRect, rootFrame: CGRect, layout: SmixLayout, nx: Double, ny: Double
) -> (
  appFrame: CGRect, snapshotRootFrame: CGRect, deviceOrientation: String,
  eventRecordOrientation: String, stampStrategy: String, resolvedPoint: CGPoint
) {
  (
    appFrame: appFrame,
    snapshotRootFrame: rootFrame,
    deviceOrientation: describeDeviceOrientation(smixDeviceOrientationNow()),
    eventRecordOrientation: describeInterfaceOrientation(
      smixDelivery(of: .zero, layout: layout).orientation),
    stampStrategy: smixEventStampStrategy.rawValue,
    resolvedPoint: CGPoint(
      x: appFrame.origin.x + appFrame.size.width * CGFloat(nx),
      y: appFrame.origin.y + appFrame.size.height * CGFloat(ny))
  )
}

/// The `/coordinate-space` answer as JSON when a tap's point would be read
/// in another space than the snapshot describes, or nil when it would not:
/// the check a host made in a request of its own before every tap.
func smixSpacesRefusal(
  appFrame: CGRect, rootFrame: CGRect, layout: SmixLayout, nx: Double, ny: Double
) -> String? {
  let a = smixSpaceAnswer(appFrame: appFrame, rootFrame: rootFrame, layout: layout, nx: nx, ny: ny)
  guard
    !CoordinateSpaceRoute.agree(
      appFrame: a.appFrame, snapshotRootFrame: a.snapshotRootFrame,
      eventRecordOrientation: a.eventRecordOrientation, stampStrategy: a.stampStrategy)
  else { return nil }
  let body = CoordinateSpaceRoute.body(
    appFrame: a.appFrame, snapshotRootFrame: a.snapshotRootFrame,
    deviceOrientation: a.deviceOrientation, eventRecordOrientation: a.eventRecordOrientation,
    stampStrategy: a.stampStrategy, nx: nx, ny: ny, resolvedPoint: a.resolvedPoint)
  return String(data: body, encoding: .utf8)
}
