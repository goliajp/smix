import Foundation

/// The nodes of an element snapshot that hold the focus, found in one walk.
///
/// A snapshot is read through Foundation KVC (`value(forKey:)`), which
/// reaches the values `dictionaryRepresentation` filters out. Each key read
/// on each node is a message to the snapshot, so the two kinds of focus are
/// looked for together and the walk stops once both are found.
public enum FocusWalk {
  public struct Hits {
    /// The first node, depth first, the focus system has focus on
    /// (`hasFocus`): what a hardware keyboard's Tab and arrows move.
    public var focusSystem: NSObject?
    /// The first node, depth first, that is the first responder
    /// (`hasKeyboardFocus`): what typed text goes into.
    public var firstResponder: NSObject?
  }

  /// Walk `root` and its `children`. `focusSystem` false leaves `hasFocus`
  /// unread: on a platform where it is not the focus system's.
  public static func find(in root: AnyObject, focusSystem: Bool) -> Hits {
    var hits = Hits()
    func done() -> Bool {
      hits.firstResponder != nil && (!focusSystem || hits.focusSystem != nil)
    }
    func walk(_ node: AnyObject) {
      guard let node = node as? NSObject else { return }
      if hits.firstResponder == nil, (node.value(forKey: "hasKeyboardFocus") as? Bool) == true {
        hits.firstResponder = node
      }
      if focusSystem, hits.focusSystem == nil, (node.value(forKey: "hasFocus") as? Bool) == true {
        hits.focusSystem = node
      }
      if done() { return }
      for kid in (node.value(forKey: "children") as? [AnyObject]) ?? [] {
        walk(kid)
        if done() { return }
      }
    }
    walk(root)
    return hits
  }

  /// A node's identifier, empty when it has none.
  public static func identifier(of node: NSObject) -> String {
    (node.value(forKey: "identifier") as? String) ?? ""
  }
}
