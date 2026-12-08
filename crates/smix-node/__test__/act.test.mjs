import { test } from 'node:test'
import assert from 'node:assert'
import http from 'node:http'

// The stateless act verbs, each crossing the async bridge to a loopback
// wire: tapById returns the runner's ok bool; inputText/pressKey/swipe
// fire and resolve. The mock also checks the request body so the boundary
// is proven to pass the argument through, not just to resolve.
function routing(handlers) {
  return http.createServer((req, res) => {
    let body = ''
    req.on('data', (c) => (body += c))
    req.on('end', () => {
      const h = handlers[req.url]
      if (!h) {
        res.writeHead(404).end()
        return
      }
      const parsed = body ? JSON.parse(body) : {}
      const reply = h(parsed)
      res.writeHead(200, { 'content-type': 'application/json' })
      res.end(JSON.stringify(reply))
    })
  })
}

test('the stateless act verbs cross the bridge and pass their args', async () => {
  const seen = {}
  const server = routing({
    '/tap-by-id': (b) => ((seen.tap = b), { ok: true }),
    '/input-text': (b) => ((seen.input = b), { ok: true }),
    '/press-key': (b) => ((seen.key = b), {}),
    '/swipe-at-norm-coord': (b) => ((seen.swipe = b), { ok: true }),
  })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  const { port } = server.address()

  try {
    const { SmixNodeDriver } = await import('../index.js')
    const d = new SmixNodeDriver(port)

    const ok = await d.tapById('btn-ok')
    assert.strictEqual(ok, true)
    assert.strictEqual(seen.tap.id, 'btn-ok')

    await d.inputText('hello')
    assert.strictEqual(seen.input.text, 'hello')

    await d.pressKey('return')
    assert.strictEqual(seen.key.key, 'return')

    await assert.rejects(d.swipe('UP'), /unknown direction: "UP"/)
    await d.swipe('up')
    // the finger moves up: it ends above where it started
    assert.deepStrictEqual(seen.swipe, { fromNx: 0.5, fromNy: 0.7, toNx: 0.5, toNy: 0.3 })
  } finally {
    await new Promise((r) => server.close(r))
  }
})

// An Apple TV's runner refuses a swipe by name; what the caller reads
// names the key press in the TypeScript SDK's spelling, and the key it
// names is one pressKey sends.
test('a television refuses a swipe and names a key press that goes through', async () => {
  const seen = {}
  const server = routing({
    '/press-key': (b) => ((seen.key = b), {}),
    '/swipe-at-norm-coord': () => ({
      ok: false,
      error: 'unsupported_on_platform',
      saw: 'an Apple TV has no touch screen',
    }),
  })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  const { port } = server.address()

  try {
    const { SmixNodeDriver } = await import('../index.js')
    const d = new SmixNodeDriver(port)

    const refused = await d.swipe('up').then(
      () => assert.fail('a television takes no swipe'),
      (e) => e.message,
    )
    assert.match(refused, /Apple TV \(tvOS\)/)
    const written = refused.match(/write `app\.pressKey\('([A-Za-z]+)'\)`/)
    assert.ok(written, refused)
    assert.strictEqual(written[1], 'arrowDown')

    await d.pressKey(written[1])
    assert.strictEqual(seen.key.key, 'arrowDown')
  } finally {
    await new Promise((r) => server.close(r))
  }
})
