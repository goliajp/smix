package dev.smix.runner

import fi.iki.elonen.NanoHTTPD.Response
import fi.iki.elonen.NanoHTTPD.IHTTPSession
import fi.iki.elonen.NanoHTTPD.newFixedLengthResponse

internal fun SmixHttpServer.serveWebViewEvalProxy(session: IHTTPSession): Response {
    // OK MEANS: reading — the script's own result is the answer;
    // this route only carries it across the proxy.
    // Runner and app under test live in separate processes; the
    // runner can't access the app's WebView instance directly. Proxy
    // HTTP to the app's shim server on port 28081 (started by
    // MainActivity onCreate via WebViewEvalServer).
    val files = HashMap<String, String>()
    session.parseBody(files)
    val payload = files["postData"] ?: "{}"
    return try {
        val url = java.net.URL("http://127.0.0.1:28081/webview-eval")
        val conn = url.openConnection() as java.net.HttpURLConnection
        conn.requestMethod = "POST"
        conn.setRequestProperty("Content-Type", "application/json")
        conn.doOutput = true
        conn.connectTimeout = 5_000
        conn.readTimeout = 6_000
        conn.outputStream.use { it.write(payload.toByteArray(Charsets.UTF_8)) }
        val status = conn.responseCode
        val stream = if (status in 200..299) conn.inputStream else conn.errorStream
        val body = stream.bufferedReader(Charsets.UTF_8).use { it.readText() }
        val statusEnum = when (status) {
            200 -> Response.Status.OK
            400 -> Response.Status.BAD_REQUEST
            500 -> Response.Status.INTERNAL_ERROR
            else -> Response.Status.lookup(status) ?: Response.Status.INTERNAL_ERROR
        }
        newFixedLengthResponse(statusEnum, "application/json", body)
    } catch (e: Throwable) {
        val body = RunnerWire.proxyFailedBody(e.message ?: e.javaClass.simpleName)
        newFixedLengthResponse(Response.Status.INTERNAL_ERROR, "application/json", body)
    }
}
