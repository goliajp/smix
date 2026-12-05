import FlyingFox
import Foundation

extension SmixRunnerServer {
  // Register the 3 /select/resolve* endpoints. Public static
  // so tests can boot a stub server + register without going through
  // full runForever signature. Each route decodes the shared
  // SelectResolveRoute.Request, dispatches to the handler with the
  // appropriate Action discriminator, and serializes the Result variant
  // via SelectResolveRoute response builders. Decode failure → 400
  // badRequest; handler throw → 500 ffiError.
  public static func registerSelectResolveRoutes(
    server: HTTPServer,
    handler: @escaping SelectResolveHandler
  ) async {
    // LONGEST WAIT /select/resolve: 0 ms
    // LONGEST WAIT /select/resolve-count: 0 ms
    // LONGEST WAIT /select/resolve-labels: 0 ms
    let routes: [(String, SelectResolveRoute.Action)] = [
      ("POST /select/resolve", .resolve),
      ("POST /select/resolve-count", .count),
      ("POST /select/resolve-labels", .labels),
    ]
    for (path, action) in routes {
      await server.appendRoute(HTTPRoute(stringLiteral: path)) { request in
        let body: Data
        do {
          body = try await request.bodyData
        } catch {
          return SelectResolveRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let req: SelectResolveRoute.Request
        do {
          req = try SelectResolveRoute.decode(body)
        } catch let e as SelectResolveRoute.DecodeError {
          return SelectResolveRoute.badRequest(reason: e.reason)
        } catch {
          return SelectResolveRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: SelectResolveRoute.ffiError(reason: "handler crashed")
        ) {
          let result = try await handler(req, action)
          switch result {
          case .ids(let ids):
            return SelectResolveRoute.successIds(ids)
          case .count(let count):
            return SelectResolveRoute.successCount(count)
          case .labels(let labels):
            return SelectResolveRoute.successLabels(labels)
          }
        }
      }
    }
  }
}
