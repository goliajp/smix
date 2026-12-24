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

    const ok = await d.tapById('btn-ok', 750)
    assert.strictEqual(ok, true)
    assert.deepStrictEqual(seen.tap, { id: 'btn-ok', lookBoundMs: 750 })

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

test('a tap bound that is not whole milliseconds from zero up is refused unsent', async () => {
  const taps = []
  const server = routing({ '/tap-by-id': (b) => (taps.push(b), { ok: true }) })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  try {
    const { SmixNodeDriver } = await import('../index.js')
    const d = new SmixNodeDriver(server.address().port)
    for (const bound of [-1, 750.9, Number.NaN, Infinity, -Infinity]) {
      await assert.rejects(d.tapById('x', bound), (e) => {
        assert.match(e.message, /^tapById: lookBoundMs \S+ is not a whole number of milliseconds from 0 up$/)
        assert.strictEqual(e.code, null)
        assert.strictEqual(e.cause, 'flow')
        return true
      }, String(bound))
    }
    // past 32 bits it is not wrapped to a short bound; past what the runner
    // takes it is refused as too long
    await assert.rejects(d.tapById('x', 2 ** 32 + 1000), /not sent — the host would wait/)
    assert.deepStrictEqual(taps, [])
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

// An Android runner, which clears and types in two requests.
async function filling(typed, act) {
  const asked = []
  const answers = {
    '/health': { ok: true, runner: 'smix-android-runner', runnerVersion: '27.0.0' },
    '/clear-text': {
      ok: true,
      status: 'ok',
      method: 'select-delete',
      held: 0,
      heldLength: 0,
      beforeLength: 7,
      focusJudged: 'in',
    },
    '/input-text': typed,
  }
  const server = routing(
    Object.fromEntries(
      Object.entries(answers).map(([path, answer]) => [
        path,
        (body) => (asked.push([path, body]), answer),
      ]),
    ),
  )
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  try {
    const { SmixNodeDriver } = await import('../index.js')
    await act(new SmixNodeDriver(server.address().port), asked)
  } finally {
    await new Promise((r) => server.close(r))
  }
}

test('fill empties the named field, types, and returns the reading', async () => {
  const typed = {
    ok: true,
    readOutcome: 'matched',
    typedLength: 5,
    beforeLength: 0,
    heldLength: 5,
    focusJudged: 'in',
  }
  await filling(typed, async (d, asked) => {
    const read = await d.fill('hello', 'email', 'HELLO', true)
    assert.strictEqual(read.readOutcome, 'matched')
    assert.strictEqual(read.beforeChars, 7)
    assert.strictEqual(read.afterChars, 5)
    assert.strictEqual(read.clearedBy, 'select-delete')
    assert.deepStrictEqual(
      asked.map(([path]) => path),
      ['/health', '/clear-text', '/input-text'],
    )
    for (const [, body] of asked.slice(1)) {
      assert.deepStrictEqual(body.tapped, { identifier: 'email' })
      assert.strictEqual(body.secret, true)
    }
    const [, sent] = asked[2]
    assert.strictEqual(sent.text, 'hello')
    assert.strictEqual(sent.reads, 'HELLO')

    await d.fill('hello', 'email')
    assert.strictEqual(asked.at(-1)[1].secret, undefined)
    assert.strictEqual(asked.at(-1)[1].reads, undefined)
  })
})

test('a refused fill rejects with its code and a hint, and an empty id sends nothing', async () => {
  const refused = {
    ok: false,
    error: 'focus_not_in_target',
    tappedTakesText: false,
    focused: { identifier: 'other-field', type: 'textField', frame: [10, 20, 100, 50] },
    waitedMs: 6000,
  }
  await filling(refused, async (d, asked) => {
    await assert.rejects(d.fill('hello', ''), {
      code: 'ELEMENT_NOT_FOUND',
      message: /has no identifier/,
    })
    assert.strictEqual(asked.length, 0)
    await assert.rejects(d.fill('hello', 'email'), {
      code: 'ELEMENT_NOT_FOUND',
      hint: 'check that nothing covers the field and that it is editable',
    })
  })
})

test('the generated declarations of fill and inputText return a TypedRead', async () => {
  const types = await readFile(new URL('../index.d.ts', import.meta.url), 'utf8')
  const lines = types.split('\n').map((line) => line.trim())
  for (const signature of [
    'fill(text: string, tappedId: string, reads?: string | undefined | null, secret?: boolean | undefined | null): Promise<TypedRead>',
    'inputText(text: string, reads?: string | undefined | null, secret?: boolean | undefined | null, tappedId?: string | undefined | null): Promise<TypedRead>',
  ]) {
    assert.strictEqual(lines.filter((line) => line === signature).length, 1, signature)
  }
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

test('a tap on an element the runner saw and could not touch rejects NOT_VISIBLE, one read nowhere SCREEN_NOT_READ', async () => {
  const answers = [
    { ok: false, lookedMs: 5012, seen: 'not-hittable' },
    { ok: false, lookedMs: 5012, seen: 'not-hittable', stillMoving: true },
    { ok: false, lookedMs: 5012, timeRanOut: true },
    { ok: false, lookedMs: 5012, seen: 'nothing' },
    { ok: false, lookedMs: 5012, seen: 'nothing', timeRanOut: true },
    { ok: false, lookedMs: 12 },
  ]
  const server = routing({ '/tap-by-id': () => answers.shift() })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  const { port } = server.address()
  try {
    const { SmixNodeDriver } = await import('../index.js')
    const d = new SmixNodeDriver(port)
    await assert.rejects(d.tapById('arrive-press', 5000), (e) => {
      assert.strictEqual(e.code, 'NOT_VISIBLE')
      assert.match(e.message, /saw id="arrive-press", not hittable after 5012 ms/)
      return true
    })
    await assert.rejects(d.tapById('arrive-press', 5000), (e) => {
      assert.strictEqual(e.code, 'NOT_VISIBLE')
      assert.match(e.message, /nothing pressed: it was still moving after 5012 ms/)
      return true
    })
    // a time that ran out before any look was read is no "not found"
    await assert.rejects(d.tapById('arrive-press', 5000), (e) => {
      assert.strictEqual(e.code, 'SCREEN_NOT_READ')
      assert.match(e.message, /ran out after 5012 ms before a look was read/)
      return true
    })
    // nothing seen, with or without the time run out, and a runner that does
    // not say, answer false as before
    assert.strictEqual(await d.tapById('arrive-press', 5000), false)
    assert.strictEqual(await d.tapById('arrive-press', 5000), false)
    assert.strictEqual(await d.tapById('arrive-press', 5000), false)
  } finally {
    await new Promise((r) => server.close(r))
  }
})
