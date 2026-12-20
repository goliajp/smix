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
      self.init(field: field, covers: windows.flatMap { $0.covers(app: app) })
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

      /// What of this window a tap must not go into. A keyboard in it covers
      /// itself and the bar above its keys (`KeyboardExtent`), in whichever
      /// window it hangs. A window that holds no focus covers all of its
      /// frame, except one with a keyboard that spans the app's height: that
      /// one draws only the keyboard. A keyboard's window shorter than the
      /// app may be the bar and the keys alone, whose top `KeyboardExtent`
      /// cannot see.
      func covers(app: [Double]) -> [[Double]] {
        guard let keyboard, let k = rect(keyboard), let w = rect(frame) else { return holdsFocus ? [] : [frame] }
        let top = KeyboardExtent.top(keyboard: k, window: w, frames: frames.compactMap(rect))
        let keys = [k.minX, top, k.width, k.maxY - top].map(Double.init)
        guard !holdsFocus, let a = rect(app), w.height < a.height else { return [keys] }
        return [keys, frame]
      }
    }

    /// Whether `point`, in the space of the frames, lies in any cover.
    public func covered(_ point: [Double]) -> Bool {
      covers.contains { FocusInTarget.holds($0, point) }
    }
  }
}

private func rect(_ f: [Double]) -> CGRect? {
  guard f.count == 4 else { return nil }
  return CGRect(x: f[0], y: f[1], width: f[2], height: f[3])
}
