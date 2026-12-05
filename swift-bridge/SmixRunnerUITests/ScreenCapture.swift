import XCTest
import SmixRunnerCore
import Vision

func smixFindTextByOCR(
  on app: XCUIApplication, text: String, locales: [String], recognitionLevel: String
) async -> (Double, Double, Double, Double)? {
  let result: (Double, Double, Double, Double)? = await Task { @MainActor in
    // Screenshot via XCUIScreen.main (already wrapped by smixGuarded
    // pattern in /tap-by-id; OCR path doesn't trigger XCTIssue in
    // normal flow but we still wrap defensively below).
    #if os(watchOS)
    // Vision has no text recognition on watchOS
    FileHandle.standardError.write(
      Data("smix-runner: find-text-by-ocr: watchOS has no text recognition\n".utf8))
    return nil as (Double, Double, Double, Double)?
    #else
    let xcImage = smixScreen(showing: app).screenshot()
    let uiImage = xcImage.image
    guard let cgImage = uiImage.cgImage else {
      FileHandle.standardError.write(
        Data("smix-runner: find-text-by-ocr: cgImage unavailable\n".utf8))
      return nil as (Double, Double, Double, Double)?
    }
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = (recognitionLevel == "fast") ? .fast : .accurate
    request.usesLanguageCorrection = true
    request.recognitionLanguages = locales
    let handler = VNImageRequestHandler(cgImage: cgImage, options: [:])
    do {
      try handler.perform([request])
    } catch {
      FileHandle.standardError.write(
        Data("smix-runner: find-text-by-ocr: perform error: \(error)\n".utf8))
      return nil
    }
    guard let observations = request.results else { return nil }
    // The rule lives in SmixRunnerCore so it can be tested without
    // a screen: FindTextByOcrRoute.pick. Two copies of "which
    // reading did they mean" is one copy that will answer
    // differently, and the answer this one gives taps things.
    let readings = observations.compactMap { $0.topCandidates(1).first?.string }
    guard let i = FindTextByOcrRoute.pick(needle: text, from: readings) else {
      return nil
    }
    // Vision bbox: bottom-left origin, y-up, normalized [0,1]
    let vbox = observations[i].boundingBox
    // Convert to UIKit: top-left origin, y-down
    let nx = Double(vbox.origin.x)
    let nyUiKit = 1.0 - Double(vbox.origin.y) - Double(vbox.size.height)
    let w = Double(vbox.size.width)
    let h = Double(vbox.size.height)
    return (nx, nyUiKit, w, h)
    #endif
  }.value
  return result
}

func smixScreenshot(on app: XCUIApplication) async -> Data? {
  return await Task { @MainActor in
    smixScreen(showing: app).screenshot().image.pngData()
  }.value
}
