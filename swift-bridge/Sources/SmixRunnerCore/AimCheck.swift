import CoreGraphics
import Foundation

/// Whether the element a touch is aimed at is still under the point, read
/// the moment before the touch goes in.
///
/// A consumer's control took itself away between the host's aim and the
/// touch; the touch went in anyway and reached what was under it, and the
/// tap was reported missed after the fact. Told what was aimed at, the
/// runner does not send that touch.
///
/// This chain lists named elements only, so an unnamed target cannot be
/// looked for in it and is touched as before; a named one is matched by
/// the host's rule — identifier when both carry one, else label.
public enum AimCheck {
  /// What is under the point instead of `target`, or nil when the touch
  /// should go in: the target is there, it has no name to look for, or the
  /// point could not be read.
  public static func gone(
    target: TapAtCoordRoute.AimTarget, chain: [HitChainEntry], readable: Bool
  ) -> String? {
    guard readable else { return nil }
    if target.identifier.isEmpty && target.label.isEmpty { return nil }
    if chain.contains(where: { same(target, $0) }) { return nil }
    if chain.isEmpty { return "nothing named" }
    return chain.prefix(3).map(describe).joined(separator: " < ")
  }

  /// Where `target` is now, said as the host says a frame, when the
  /// snapshot finds it more than a point from where the host saw it; nil
  /// when it is where it was, is not at the point (see `gone`), has no name
  /// to look for, or the point could not be read.
  ///
  /// The second of the two readings that must agree before a touch, taken
  /// as close to the touch as it can be: the host aims from one reading of
  /// the tree and sends the frame it saw.
  public static func moved(
    target: TapAtCoordRoute.AimTarget, chain: [HitChainEntry], readable: Bool
  ) -> String? {
    guard readable, !(target.identifier.isEmpty && target.label.isEmpty) else { return nil }
    // A control and the text inside it can carry the same name, nested at
    // the same point (a UIButton and its title): the target has moved only
    // when no element of its name is where the host saw it.
    let named = chain.filter { same(target, $0) }.map(\.frame)
    let a = target.frame
    let off = { (p: CGFloat, q: CGFloat) in abs(p - q) >= 1 }
    let still = { (r: CGRect) in
      !(off(a.minX, r.minX) || off(a.minY, r.minY) || off(a.width, r.width) || off(a.height, r.height))
    }
    guard let now = named.first, !named.contains(where: still) else { return nil }
    return "\(describe(target)) is at \(box(now)), not \(box(a))"
  }

  private static func box(_ r: CGRect) -> String {
    String(format: "(%.0f,%.0f %.0f×%.0f)", r.minX, r.minY, r.width, r.height)
  }

  private static func describe(_ t: TapAtCoordRoute.AimTarget) -> String {
    t.identifier.isEmpty ? "\"\(t.label)\"" : "id=\(t.identifier)"
  }

  private static func same(_ t: TapAtCoordRoute.AimTarget, _ e: HitChainEntry) -> Bool {
    if !t.identifier.isEmpty && !e.identifier.isEmpty { return t.identifier == e.identifier }
    if !t.label.isEmpty && !e.label.isEmpty { return t.label == e.label }
    return false
  }

  private static func describe(_ e: HitChainEntry) -> String {
    e.identifier.isEmpty ? "\"\(e.label)\"" : "id=\(e.identifier)"
  }
}
