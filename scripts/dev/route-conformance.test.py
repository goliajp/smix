#!/usr/bin/env python3
"""A route must come from the HTTP server's dispatch and resolve on that server."""
import tempfile
import unittest
from pathlib import Path

from _android_routes import android_routes


class AndroidDispatchTest(unittest.TestCase):
    def test_published_runner_dispatches_health_and_session_lifecycle(self):
        root = Path(__file__).resolve().parents[2]
        routes = android_routes(root / "android-runner/app/src/androidTest/kotlin")
        self.assertIn(("/health", "GET", "serveHealth", ""), routes)
        self.assertIn(("/session/terminate-app", "POST", "serveSessionAppLifecycle",
                       "session, terminate = true"), routes)

    def test_dispatch_reaches_only_server_handlers(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            entry = root / "Server.kt"
            child = root / "routes"
            child.mkdir()
            handler = child / "Tree.kt"
            handler.write_text("internal fun SmixHttpServer.serveTree() = tree()")
            branch = 'uri == "/tree" && session.method == Method.GET -> serveTree()'
            lifecycle = ('uri == "/session/terminate-app" && session.method == Method.POST -> '
                         'serveSessionAppLifecycle(session, terminate = true)')
            source = """class SmixHttpServer {
                override fun serve(session: IHTTPSession): Response {
                    val response = try { when {
                        BRANCH
                        LIFECYCLE
                        else -> serveNotImplemented(uri, session.method.name)
                    } } catch (e: Throwable) { error(e) }
                    return response
                }
                private fun serveSessionAppLifecycle(session: IHTTPSession, terminate: Boolean) = ok()
                private fun serveNotImplemented(uri: String, method: String) = unsupported()
            }""".replace("BRANCH", branch).replace("LIFECYCLE", lifecycle)
            entry.write_text(source)
            self.assertEqual([r[0] for r in android_routes(root)], ["/tree", "/session/terminate-app"])
            entry.write_text(source.replace(branch, "// " + branch))
            self.assertEqual([r[0] for r in android_routes(root)], ["/session/terminate-app"])
            for modified, message in [(source.replace(branch, branch + "\n" + branch), "duplicate"),
                                      (source.replace("terminate = true", "terminate = false"), "lifecycle")]:
                entry.write_text(modified)
                with self.assertRaisesRegex(ValueError, message):
                    android_routes(root)
            entry.write_text(source)
            handler.write_text("fun serveTree() = tree() // SmixHttpServer.serveTree()")
            with self.assertRaisesRegex(ValueError, "GET /tree: expected one serveTree"):
                android_routes(root)


if __name__ == "__main__":
    unittest.main()
