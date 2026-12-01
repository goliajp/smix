import SwiftUI

/// Controls whose state a selector can ask about: a segmented picker
/// (info selected), a switch that starts off, one that starts on, and a
/// disabled button. Two switches rather than a tap on one: what a tap on a
/// SwiftUI toggle's row does is not what this screen is for.
struct StateView: View {
  @State private var tab = "info"
  @State private var off = false
  @State private var on = true

  var body: some View {
    VStack(spacing: 24) {
      Picker("tab", selection: $tab) {
        ForEach(["info", "logs", "device"], id: \.self) { Text($0).tag($0) }
      }
      .pickerStyle(.segmented)
      Toggle("Wi-Fi", isOn: $off).accessibilityIdentifier("state-switch-off")
      Toggle("Bluetooth", isOn: $on).accessibilityIdentifier("state-switch-on")
      Button("disabled") {}.disabled(true).accessibilityIdentifier("state-disabled")
    }
    .padding()
  }
}
