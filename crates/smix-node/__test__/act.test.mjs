import { test } from 'node:test'
import assert from 'node:assert'
import { readFile } from 'node:fs/promises'
import http from 'node:http'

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
    '/input-text': (b) => ((seen.input = b), { ok: true, readOutcome: 'matched' }),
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

    const read = await d.inputText('hello')
    assert.strictEqual(read.readOutcome, 'matched')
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

test('inputText rejects a different read and sends the tapped id for a focus refusal', async () => {
  const inputs = []
  const server = routing({
    '/input-text': (body) => {
      inputs.push(body)
      if (inputs.length === 1) {
        return {
          ok: false,
          error: 'text_did_not_land',
          readOutcome: 'differs',
          typedLength: 5,
          beforeLength: 0,
          heldLength: 5,
          heldText: 'other',
        }
      }
      return {
        ok: false,
        error: 'focus_not_in_target',
        tappedTakesText: false,
        focused: { identifier: 'other-field', type: 'textField', frame: [10, 20, 100, 50] },
        waitedMs: 6000,
      }
    },
  })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  try {
    const { SmixNodeDriver } = await import('../index.js')
    const d = new SmixNodeDriver(server.address().port)
    await assert.rejects(d.inputText('hello'), { code: 'ASSERTION_FAILED' })
    await assert.rejects(d.inputText('hello', undefined, undefined, 'email'), {
      code: 'ELEMENT_NOT_FOUND',
    })
    assert.strictEqual(inputs.length, 2)
    assert.deepStrictEqual(inputs[1].tapped, { identifier: 'email' })
  } finally {
    await new Promise((r) => server.close(r))
  }
})

test('the generated inputText declaration returns a TypedRead', async () => {
  const types = await readFile(new URL('../index.d.ts', import.meta.url), 'utf8')
  const signature =
    'inputText(text: string, reads?: string | undefined | null, secret?: boolean | undefined | null, tappedId?: string | undefined | null): Promise<TypedRead>'
  const lines = types.split('\n').map((line) => line.trim())
  assert.strictEqual(lines.filter((line) => line === signature).length, 1)
  assert.strictEqual(lines.filter((line) => line === 'export interface TypedRead {').length, 1)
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
