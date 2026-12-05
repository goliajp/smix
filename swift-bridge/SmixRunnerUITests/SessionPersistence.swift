import XCTest

struct SessionPersistence {
  // Session persistence across XCTest lifecycle.
  //
  // The runner runs INSIDE the sim; its writable Documents dir
  // persists across xcodebuild restarts. Every mutation flushes the
  // session table to `~/Documents/smix-sessions.json`, and boot
  // rehydrates whatever was there. `smix runner cycle` (host side)
  // preserves the file — consumer's `Session-Id` survives the cycle.
  //
  // Persisted schema:
  //   {"schema":1,"sessions":[{"sessionId","bundleId","openedAtMs",
  //                             "lastActivatedAtMs"}]}
  //
  // The XCUIApplication reference is NOT persisted — it's a live
  // binding to XCTest infrastructure. On boot each session is
  // rehydrated with a fresh XCUIApplication(bundleIdentifier:) —
  // NO .activate() call, the client's next request handles that.
  let sessionsFileURL: URL = {
    let docs = FileManager.default.urls(for: .documentDirectory,
                                        in: .userDomainMask)[0]
    return docs.appendingPathComponent("smix-sessions.json")
  }()
  struct PersistedSession: Codable {
    let sessionId: String
    let bundleId: String
    let openedAtMs: UInt64
    let lastActivatedAtMs: UInt64
  }
  struct SessionsFile: Codable {
    let schema: Int
    let sessions: [PersistedSession]
  }
  // Serialize table → file. Caller holds `sessions` lock or is
  // otherwise single-writer. Best-effort: write failures log to
  // stderr and don't affect the running session.
  func save(_ sessionTable: [String: SessionEntry]) {
    var records: [PersistedSession] = []
    for (sid, entry) in sessionTable {
      let openedMs = UInt64(entry.lastActivatedAt.timeIntervalSince1970 * 1000)
      records.append(PersistedSession(
        sessionId: sid,
        bundleId: entry.bundleId,
        openedAtMs: openedMs,
        lastActivatedAtMs: openedMs
      ))
    }
    let file = SessionsFile(schema: 1, sessions: records)
    do {
      let data = try JSONEncoder().encode(file)
      // Atomic-rename write via .atomic option (Cocoa spelling of
      // rename(2)-based crash-safe overwrite).
      try data.write(to: sessionsFileURL, options: .atomic)
    } catch {
      FileHandle.standardError.write(
        Data("smix-runner: sessions persist failed: \(error)\n".utf8))
    }
  }

  // Rehydrate the table from disk (called once at boot before the
  // server starts). Returns synchronously; failures start empty.
  func restore(into sessionTable: inout [String: SessionEntry], app: XCUIApplication, bundleId: String) {
    guard FileManager.default.fileExists(atPath: sessionsFileURL.path) else {
      return
    }
    do {
      let data = try Data(contentsOf: sessionsFileURL)
      let file = try JSONDecoder().decode(SessionsFile.self, from: data)
      guard file.schema == 1 else {
        FileHandle.standardError.write(
          Data("smix-runner: sessions schema=\(file.schema) unknown; ignoring\n".utf8))
        return
      }
      let now = Date()
      for record in file.sessions {
        let target = (record.bundleId == bundleId)
          ? app
          : XCUIApplication(bundleIdentifier: record.bundleId)
        let entry = SessionEntry(
          bundleId: record.bundleId,
          app: target,
          lastActivatedAt: Date(timeIntervalSince1970: TimeInterval(record.lastActivatedAtMs) / 1000),
          lastAccessedAt: now
        )
        sessionTable[record.sessionId] = entry
      }
      FileHandle.standardError.write(
        Data("smix-runner: rehydrated \(file.sessions.count) session(s) from \(sessionsFileURL.path)\n".utf8))
    } catch {
      FileHandle.standardError.write(
        Data("smix-runner: sessions rehydrate failed: \(error)\n".utf8))
    }
  }
}
