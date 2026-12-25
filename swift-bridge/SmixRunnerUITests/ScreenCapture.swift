import XCTest
import SmixRunnerCore
import Vision

func smixFindTextByOCR(
  on app: XCUIApplication, text: String, locales: [String], recognitionLevel: String
) async -> [(Double, Double, Double, Double)] {
  let result: [(Double, Double, Double, Double)] = await Task { @MainActor in
    // Screenshot via XCUIScreen.main (already wrapped by smixGuarded
    // pattern in /tap-by-id; OCR path doesn't trigger XCTIssue in
    // normal flow but we still wrap defensively below).
    #if os(watchOS)
    // Vision has no text recognition on watchOS
    FileHandle.standardError.write(
      Data("smix-runner: find-text-by-ocr: watchOS has no text recognition\n".utf8))
    return [] as [(Double, Double, Double, Double)]
    #else
    let xcImage = smixScreen(showing: app).screenshot()
    let uiImage = xcImage.image
    guard let cgImage = uiImage.cgImage else {
      FileHandle.standardError.write(
        Data("smix-runner: find-text-by-ocr: cgImage unavailable\n".utf8))
      return [] as [(Double, Double, Double, Double)]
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
      return []
    }
    guard let observations = request.results else { return [] }
    // The rule lives in SmixRunnerCore so it can be tested without
    // a screen: FindTextByOcrRoute.matches. Two copies of "which
    // reading did they mean" is one copy that will answer
    // differently, and the answer this one gives taps things.
    let read = observations.compactMap { o in o.topCandidates(1).first.map { ($0.string, o.boundingBox) } }
    return FindTextByOcrRoute.matches(needle: text, in: read.map(\.0)).map { i in
      // Vision bbox: bottom-left origin, y-up, normalized [0,1]
      let vbox = read[i].1
      // Convert to UIKit: top-left origin, y-down
      let nx = Double(vbox.origin.x)
      let nyUiKit = 1.0 - Double(vbox.origin.y) - Double(vbox.size.height)
      return (nx, nyUiKit, Double(vbox.size.width), Double(vbox.size.height))
    }
    #endif
  }.value
  return result
}

func smixScreenshot(on app: XCUIApplication) async -> Data? {
  return await Task { @MainActor in
    smixScreen(showing: app).screenshot().image.pngData()
  }.value
}
