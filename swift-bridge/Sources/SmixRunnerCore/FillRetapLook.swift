import CoreGraphics

extension FillSequence {
  /// One look at the app before a clear taps again: the frame of the element
  /// holding the keyboard focus and what is drawn over the app's window, both
  /// from the same snapshot. A field low on a screen that does not scroll can
  /// sit under the keyboard after the first tap, and a tap at its place
  /// would press a key, or return and submit the form.
  public struct RetapLook: Equatable, Sendable {
    /// `[x, y, width, height]`; nil when no element in the look holds the focus
    public var field: [Double]?
    /// frames a tap must not go into
    public var covers: [[Double]]

    public init(field: [Double]?, covers: [[Double]]) {
      (self.field, self.covers) = (field, covers)
    }

    /// The look made of the app's windows; `app` is the app's frame.
    public init(field: [Double]?, app: [Double], windows: [Window]) {
      self.init(field: field, covers: windows.flatMap { $0.covers(app: app, field: field) })
    }

    /// One window of the app's snapshot.
    public struct Window: Equatable, Sendable {
      public var frame: [Double]
      /// an element in it holds the keyboard focus
      public var holdsFocus: Bool
      /// the frame of the keyboard in it, if any
      public var keyboard: [Double]?
      /// the frames of every element in it; read only with `keyboard`
      public var frames: [[Double]]

      public init(frame: [Double], holdsFocus: Bool, keyboard: [Double]? = nil, frames: [[Double]] = []) {
        (self.frame, self.holdsFocus, self.keyboard, self.frames) = (frame, holdsFocus, keyboard, frames)
      }

      /// What of this window a tap must not go into: its keyboard from the
      /// bar on the keys' upper edge (`barTop`) down to the row of system
      /// keys under them (`keysBottom`), and all of the window when
      /// it holds no focus and is shorter than the app, as an alert's window
      /// is. A window that spans the app draws more than it shows: on an
      /// iOS 27 simulator the app's window, a window holding only the input
      /// view's host and the keyboard's own window all span the screen, so
      /// such a window covers nothing beyond its keyboard.
      func covers(app: [Double], field: [Double]? = nil) -> [[Double]] {
        var out: [[Double]] = []
        if let keyboard, let k = rect(keyboard) {
          let top = barTop(keyboard: k, field: field.flatMap(rect))
          out.append([k.minX, top, k.width, keysBottom(keyboard: k) - top].map(Double.init))
        }
        if !holdsFocus, let w = rect(frame), let a = rect(app), w.height < a.height { out.append(frame) }
        return out
      }

      /// The top of the bar drawn on the keys: the highest frame of this
      /// window that is about as wide as the keyboard, starts above its keys
      /// by no more than their own height and reaches down to their upper
      /// edge. In the window that holds the focus, a frame that holds the
      /// whole focused field is the app's content, not a bar; in the
      /// keyboard's own window every such frame is the bar, even one that
      /// holds a field lying behind the keyboard. Measured on an iOS 27
      /// simulator with the keys from y=590: the bar's container starts at
      /// 573 over a text field, at 546 over a password field and at 505
      /// over a web page's field.
      func barTop(keyboard k: CGRect, field: CGRect?) -> CGFloat {
        frames.compactMap(rect)
          .filter { f in
            f.minX <= k.minX + 1 && f.maxX >= k.maxX - 1 && f.maxY >= k.minY - 1
              && f.minY < k.minY && k.minY - f.minY <= k.height
              && !(holdsFocus && field.map(f.contains) == true)
          }
          .map(\.minY)
          .reduce(k.minY, min)
      }

      /// The bottom of the keyboard with the system keys under it: the
      /// lowest bottom edge of the frames of this window that are about as
      /// wide as the keyboard and hold its keys from top to bottom. XCUITest's
      /// keyboard element ends above the row holding the Emoji and dictation
      /// keys; on an iOS 27 simulator (402x874) the keys run from 590 to 816
      /// and that row sits in their container down to 874.
      func keysBottom(keyboard k: CGRect) -> CGFloat {
        frames.compactMap(rect)
          .filter { f in
            f.minX <= k.minX + 1 && f.maxX >= k.maxX - 1 && f.minY <= k.minY + 1 && f.maxY >= k.maxY - 1
          }
          .map(\.maxY)
          .reduce(k.maxY, max)
      }
    }

    /// Whether `point`, in the space of the frames, lies in any cover.
    public func covered(_ point: [Double]) -> Bool {
      cover(holding: point) != nil
    }

    /// The first cover `point` lies in.
    public func cover(holding point: [Double]) -> [Double]? {
      covers.first { FocusInTarget.holds($0, point) }
    }
  }
}

private func rect(_ f: [Double]) -> CGRect? {
  guard f.count == 4 else { return nil }
  return CGRect(x: f[0], y: f[1], width: f[2], height: f[3])
}
