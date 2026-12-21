import { test } from 'node:test'
import assert from 'node:assert'
import http from 'node:http'

// A failed call rejects with an Error that keeps the runner error's own
// words as its message and carries, beside them, the code and the cause
// the CLI gives the same error, and the hint when there is one.
function runner(handlers) {
  const asked = []
  const server = http.createServer((req, res) => {
    req.resume()
    req.on('end', () => {
      asked.push(`${req.method} ${req.url}`)
      const h = handlers[req.url]
      if (!h) {
        res.writeHead(404).end()
        return
      }
      res.writeHead(200, { 'content-type': 'application/json' })
      res.end(JSON.stringify(h()))
    })
  })
  return { server, asked }
}

async function listening(server) {
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  return server.address().port
}

test('a route the runner lacks rejects with the code, the cause and what /health said', async () => {
  const { server, asked } = runner({
    '/health': () => ({ ok: true, runnerVersion: '26.16.0' }),
  })
  const port = await listening(server)
  try {
    const { SmixNodeDriver } = await import('../index.js')
    const err = await new SmixNodeDriver(port).tapById('save', 0).then(
      () => assert.fail('no /tap-by-id route'),
      (e) => e,
    )
    assert.ok(err instanceof Error)
    assert.strictEqual(err.message, 'runner /tap-by-id returned status 404: ')
    assert.strictEqual(err.code, 'DRIVER_ERROR')
    assert.strictEqual(err.cause, 'smix')
    assert.match(err.hint, /Its `\/health` says it is runner 26\.16\.0; this smix is /)
    assert.deepStrictEqual(asked, ['POST /tap-by-id', 'GET /health'])
  } finally {
    await new Promise((r) => server.close(r))
  }
})

test('nothing on the port is the machine’s', async () => {
  const { SmixNodeDriver } = await import('../index.js')
  // port 1 of loopback: nothing listens there
  const err = await new SmixNodeDriver(1).snapshotTree().then(
    () => assert.fail('nothing listens'),
    (e) => e,
  )
  assert.strictEqual(err.code, 'DRIVER_ERROR')
  assert.strictEqual(err.cause, 'host')
})

test('a value refused before any request is the caller’s and has no code', async () => {
  const { SmixNodeDriver } = await import('../index.js')
  const d = new SmixNodeDriver(1)
  let checked = 0
  for (const call of [() => d.pressKey('banana'), () => d.swipe('UP')]) {
    const err = await call().then(
      () => assert.fail('refused'),
      (e) => e,
    )
    assert.strictEqual(err.code, null, err.message)
    assert.strictEqual(err.cause, 'flow', err.message)
    assert.strictEqual(err.hint, null, err.message)
    checked += 1
  }
  assert.strictEqual(checked, 2)
})
