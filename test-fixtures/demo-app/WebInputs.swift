import UIKit
import WebKit

/// A text input and a text area of a web page, with a line under each that
/// shows what its script reads from the control: page text, so it is told
/// apart from the control and from its placeholder.
final class WebInputs: WKWebView {
  private static let page = """
    <!doctype html><meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1">
    <style>
    body { margin: 4px; font: 17px sans-serif }
    input, textarea { box-sizing: border-box; width: 100%; height: 36px; font: inherit }
    </style>
    <input id="web_input" placeholder="web ph" autocapitalize="off" autocorrect="off" spellcheck="false"
      oninput="web_mirror.textContent = 'input: ' + value">
    <div id="web_mirror">input: </div>
    <textarea id="web_area" autocapitalize="off" autocorrect="off" spellcheck="false"
      oninput="web_area_mirror.textContent = 'area: ' + value"></textarea>
    <div id="web_area_mirror">area: </div>
    """

  init() {
    super.init(frame: .zero, configuration: WKWebViewConfiguration())
    load()
  }

  required init?(coder: NSCoder) { fatalError("made in code only") }

  func load() { loadHTMLString(Self.page, baseURL: nil) }
}
