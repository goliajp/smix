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

    /// The look made of the app's windows.
    public init(field: [Double]?, windows: [Window]) {
      self.init(field: field, covers: windows.compactMap(\.cover))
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

      /// What of this window a tap must not go into. The keyboard's window
      /// spans the screen and draws only the keyboard and the bar above its
      /// keys, so it covers that much (`KeyboardExtent`); any other window
      /// but the focused field's covers all of its frame.
      var cover: [Double]? {
        guard !holdsFocus else { return nil }
        guard let keyboard, let k = rect(keyboard), let w = rect(frame) else { return frame }
        let top = KeyboardExtent.top(keyboard: k, window: w, frames: frames.compactMap(rect))
        return [k.minX, top, k.width, k.maxY - top].map(Double.init)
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
