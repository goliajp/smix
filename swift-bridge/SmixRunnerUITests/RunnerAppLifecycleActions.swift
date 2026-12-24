import XCTest
import SmixRunnerCore

extension RunnerActions {
    // Categorization for /tree unavailable envelope. UITest-scope
    // logic: read `XCUIApplication.state` and say what it says.
    //
    // The request does not always name a bundle — `smix describe`
    // sends no `App-Bundle-Id` header — and this used to answer
    // `unknown` in that case, from a runner that was started with
    // `--app` and has known which app it drives the whole time.
    // The answer was "I have no idea" while the fact sat in scope.
    //
    // An earlier comment here claimed this scans
    // ~/Library/Logs/DiagnosticReports/ for a recent .ips. It does
    // not, and it cannot: this code runs inside the simulator, and
    // that directory is on the host.
  var unavailableReasonInferer: SmixRunnerServer.UnavailableReasonInferer {
    { requestBundleId in
      let target = requestBundleId.flatMap { $0.isEmpty ? nil : $0 } ?? bundleId
      guard !target.isEmpty else { return .unknown }
      let state = await SmixRunnerServer.onMain {
        XCUIApplication(bundleIdentifier: target).state
      }
      switch state {
      case .notRunning:
        return .notRunning
      case .runningForeground, .runningBackground, .runningBackgroundSuspended:
        return .aliveButTreeEmpty
      case .unknown:
        return .unknown
      @unknown default:
        return .unknown
      }
    }
  }

  var appRunningWaiter: SmixRunnerServer.AppRunningWaiter {
    { bundleId, until in
      await SmixRunnerServer.onMain {
        let app = XCUIApplication(bundleIdentifier: bundleId)
        return AppLaunchedRoute.look(
          until: until,
          wait: { _ = app.wait(for: .runningForeground, timeout: $0) },
          state: {
            switch app.state {
            case .runningForeground: return "running-foreground"
            case .runningBackground, .runningBackgroundSuspended: return "running-background"
            case .notRunning: return "not-running"
            default: return "unknown"
            }
          })
      }
    }
  }

    // App-rebind half of `POST /soft-cycle`. Terminate + launch the
    // runner-bound app fresh — the SAME semantics `up()`'s boot
    // `app.launch()` gives a hard cycle — so a soft cycle is a faster
    // equivalent, not a weaker one (an activate-only rebind would leave
    // the app in its prior state, silently narrowing what `cycle`
    // means). The FlyingFox bounce that follows is the runner core's
    // concern (`runServerLoop`).
  var softCycleHandler: SmixRunnerServer.SoftCycleHandler {
    {
      await SmixRunnerServer.onMain {
        app.terminate()
        app.launch()
      }
      return SmixRunnerServer.SoftCycleOutcome(rebound: true, mode: "relaunch")
    }
  }

    // Reports, and moves nothing. The orientation below is read off
    // the same constant the synthesised events are built with rather
    // than described in a comment, so the route cannot claim one
    // thing while the touches do another.
  var coordinateSpaceHandler: SmixRunnerServer.CoordinateSpaceHandler {
    { nx, ny in
      let app = await resolveApp()
      var answer = (
        appFrame: CGRect.zero, snapshotRootFrame: CGRect.zero, deviceOrientation: "unknown",
        eventRecordOrientation: "unknown", stampStrategy: smixEventStampStrategy.rawValue,
        resolvedPoint: CGPoint.zero)
      _ = smixGuarded("coordinate-space") {
        let frame = smixAppFrame(app)
        let root = (try? app.snapshot()).map {
          convertSnapshot($0).inInterfaceShape(landscape: smixInterfaceIsLandscape(app)).frame
        } ?? .zero
        answer = smixSpaceAnswer(appFrame: frame, rootFrame: root, layout: smixLayout(of: app), nx: nx, ny: ny)
        return true
      }
      return answer
    }
  }
}
