import SwiftUI
import UserNotifications

/// The app's side of asking for notifications: how many presses the ask
/// button received, and what the system answered the last request with.
/// The label that reads the system's setting says "unasked" both when the
/// press never arrived and when the system answered without a prompt;
/// this tells the two apart. `pending` is a request the system has not
/// answered yet, which is what it is while its prompt stands.
final class NotificationAsk: ObservableObject {
  @Published private(set) var presses = 0
  @Published private(set) var answer = "unanswered"

  var said: String { "asks \(presses) \(answer)" }

  func ask(then done: @escaping () -> Void) {
    presses += 1
    answer = "pending"
    UNUserNotificationCenter.current().requestAuthorization(options: [.alert]) { granted, error in
      let said = error.map { "error \($0.localizedDescription)" } ?? (granted ? "granted" : "denied")
      DispatchQueue.main.async { self.answer = said }
      done()
    }
  }
}
