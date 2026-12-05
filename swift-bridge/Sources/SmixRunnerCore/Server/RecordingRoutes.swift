import FlyingFox
import Foundation

extension SmixRunnerServer {
  func registerRecordingRoutes(
    server: HTTPServer,
    recordHandlers: RecordHandlers?
  ) async {
    // POST /record/start, POST /record/stop, GET /record/poll.
    // Recorder is gated by `SMIX_RECORD_ENABLED` env in UITest setUp (default
    // off — zero v1.x impact). When the handler triple isn't wired (env off
    // or older UITest target), the routes simply aren't registered.
    if let recordHandlers {
      // OK MEANS: bookkeeping — the runner began keeping a record of what it is asked to do.
      // LONGEST WAIT /record/start: 0 ms
      await server.appendRoute("POST /record/start") { request in
        let body: Data
        do { body = try await request.bodyData } catch {
          return RecordRoute.badRequest(reason: "failed to read body: \(error)")
        }
        do { _ = try RecordRoute.decodeStart(body) }
        catch let e as RecordRoute.DecodeError { return RecordRoute.badRequest(reason: "\(e)") }
        catch { return RecordRoute.badRequest(reason: "\(error)") }
        return await Self.contextGuardedResponse(request: request,
          fallback: RecordRoute.handlerCrashed()
        ) {
          await recordHandlers.start()
          return RecordRoute.startSuccess()
        }
      }
      // OK MEANS: bookkeeping — the runner stopped keeping that record.
      // LONGEST WAIT /record/stop: 0 ms
      await server.appendRoute("POST /record/stop") { request in
        let body: Data
        do { body = try await request.bodyData } catch {
          return RecordRoute.badRequest(reason: "failed to read body: \(error)")
        }
        do { _ = try RecordRoute.decodeStop(body) }
        catch let e as RecordRoute.DecodeError { return RecordRoute.badRequest(reason: "\(e)") }
        catch { return RecordRoute.badRequest(reason: "\(error)") }
        return await Self.contextGuardedResponse(request: request,
          fallback: RecordRoute.handlerCrashed()
        ) {
          let events = await recordHandlers.stop()
          return RecordRoute.stopSuccess(events: events)
        }
      }
      // LONGEST WAIT /record/poll: 0 ms
      await server.appendRoute("GET /record/poll") { _ in
        // /record/poll doesn't touch the target app — bare guardedResponse.
        return await Self.guardedResponse(
          fallback: RecordRoute.handlerCrashed()
        ) {
          let events = await recordHandlers.poll()
          return RecordRoute.pollSuccess(events: events)
        }
      }
    }

  }
}
