import Foundation

/// What `/tap-by-id` does once the looking has ended: the reads before the
/// press, and the press.
public enum TapByIdFlow {
  /// The answer for `ending`. `point` and `layout` ask XCUITest, nil when
  /// they failed; with `pastBound` the time left is read before each of them
  /// and directly before `press`, and once it has run out nothing more is
  /// asked or pressed. A press that was sent is never cut.
  public static func finish<Element, Point, Layout>(
    _ ending: TargetLook.Ending<Element>, record: TapByIdRecord, pastBound: PastBound?,
    point: (Element) -> Point?, layout: () -> Layout?,
    press: (Point, Layout) async -> Bool
  ) async -> TapByIdRoute.Answer {
    record.lookEnded()
    let ranOut = { pastBound?.ranOut == true }
    func cut(_ last: TargetLook.LastRead) -> TapByIdRoute.Answer {
      record.ranOut()
      switch last {
      case .nothing: return record.answer(ok: false, seen: .nothing)
      case .element: return record.answer(ok: false, seen: .notHittable)
      case .none: return record.answer(ok: false)
      }
    }
    let found: Element
    switch ending {
    case .reached(let element): found = element
    case .sawNothing: return record.answer(ok: false, seen: .nothing)
    case .sawUnreachable: return record.answer(ok: false, seen: .notHittable)
    case .sawMoving: return record.answer(ok: false, seen: .notHittable, stillMoving: true)
    case .raised: return record.answer(ok: false)
    case .ranOut(let last): return cut(last)
    }
    if ranOut() { return cut(.element) }
    guard let at = point(found) else { return record.answer(ok: false) }
    if ranOut() { return cut(.element) }
    guard let laidOut = layout() else { return record.answer(ok: false) }
    if ranOut() { return cut(.element) }
    return record.answer(ok: await press(at, laidOut))
  }
}
