import { describe, expect, it } from 'vitest'
import http from 'node:http'
import { App } from '../App.js'
import { loadNodeDriver, loadNodeResolver } from '../loadNodeDriver.js'
import { MockSelectorResolver } from '../SelectorResolver.js'
import { Selector, encodeSelectorJson } from '../Selector.js'
import { Smix, bundleId } from '../Smix.js'

// Drives through the REAL @goliapkg/smix-node addon (resolved via the bun
// workspace) against a node:http loopback fake wire — no device, no publish.
// This is the seam's production leg: a real SmixNodeDriver satisfies NodeDriver
// and crosses napi to the loopback, the same shape C2 loopback-tested at the
// crate, now reached through smix-rn's loadNodeDriver factory.
const A11Y_ROOT =
  '{"rawType":"application","identifier":"root","enabled":true,"selected":false,"hasFocus":false,"visible":true,"bounds":{"x":0,"y":0,"w":0,"h":0}}'

type Routes = Record<string, (body: Record<string, unknown>) => unknown>

interface Wire {
  port: number
  seen: Record<string, unknown>
  /** Every request in the order it came, with its body. */
  asked: [string, string][]
  close: () => Promise<void>
}

async function startFakeWire(routes: Routes = {}): Promise<Wire> {
  const seen: Record<string, unknown> = {}
  const asked: [string, string][] = []
  const server = http.createServer((req, res) => {
    let body = ''
    req.on('data', (c) => (body += c))
    req.on('end', () => {
      const parsed = body ? JSON.parse(body) : {}
      // by path: a look asks `/tree?hollow=…`, and the real runner
      // routes on the path whatever the query says
      const path = (req.url ?? '').split('?')[0] ?? ''
      seen[path] = parsed
      asked.push([req.url ?? '', body])
      const route = routes[path]
      const reply = route
        ? JSON.stringify(route(parsed))
        : path === '/tree'
          ? A11Y_ROOT
          : path === '/session/open'
            ? '{"sessionId":"s-1"}'
            : '{"ok":true}'
      res.writeHead(200, { 'content-type': 'application/json' })
      res.end(reply)
    })
  })
  await new Promise<void>((r) => server.listen(0, '127.0.0.1', () => r()))
  const addr = server.address()
  const port = typeof addr === 'object' && addr ? addr.port : 0
  // Keep-alive stays on, as it is on the real runner; `close` drops the
  // connections the addon's pool is holding before it waits.
  //
  // `server.close()` waits for every open socket to end, and the addon
  // keeps its idle one. Measured on a 2-core Linux box (`taskset -c
  // 0,1`, lx64, 2026-09-24/25, ten runs each): every request finished in
  // 3–70 ms, and in 9 of 10 runs a test then sat out its whole timeout
  // inside this `close`. Dropping the connections first: 10/10 in under
  // half a second. The same wire in a process of its own, with four busy
  // loops on those two cores: 10/10. What stalled was this stand-in's
  // teardown, not a request on a reused connection — 11.0 read it as the
  // latter and answered `connection: close` on every reply.
  return {
    port,
    seen,
    asked,
    close: () =>
      new Promise((r) => {
        server.closeAllConnections()
        server.close(() => r())
      }),
  }
}

/**
 * One field that holds what is typed, as each platform's runner answers for
 * it: iOS empties and types in one request, Android in two.
 */
function oneField(platform: 'ios' | 'android') {
  const field = { text: '' }
  const type = (body: Record<string, unknown>, beforeLength: number) => {
    field.text += body.text
    return {
      ok: true,
      readOutcome: 'matched',
      typedLength: (body.text as string).length,
      beforeLength,
      heldLength: field.text.length,
      focusJudged: 'in',
    }
  }
  const empty = () => {
    const held = field.text.length
    field.text = ''
    return held
  }
  const routes: Routes =
    platform === 'ios'
      ? { '/fill': (body) => type(body, body.clearFirst ? empty() : field.text.length) }
      : {
          '/health': () => ({ ok: true, runner: 'smix-android-runner', runnerVersion: '27.0.0' }),
          '/clear-text': () => ({
            ok: true,
            status: 'ok',
            beforeLength: empty(),
            held: 0,
            heldLength: 0,
            focusJudged: 'in',
          }),
          '/input-text': (body) => type(body, field.text.length),
        }
  return { field, routes }
}

describe('smix-rn drives through the real napi addon (C4)', () => {
  it('loadNodeDriver resolves a real SmixNodeDriver satisfying the seam', async () => {
    const driver = await loadNodeDriver(1)
    expect(typeof driver.snapshotTree).toBe('function')
    expect(typeof driver.tapById).toBe('function')
    expect(typeof driver.openSession).toBe('function')
  })

  it('snapshotTree crosses the real .node to the loopback wire', async () => {
    const wire = await startFakeWire()
    try {
      const driver = await loadNodeDriver(wire.port)
      const answer = JSON.parse(await driver.snapshotTree())
      // Since v10 the tree arrives with the reader that produced it. The
      // two are not interchangeable: a screen the accessibility reader has
      // gone blind on and a screen with nothing on it are the same shape
      // without the source, which is why it travels with the tree rather
      // than beside it.
      expect(answer.source).toBe('a11y')
      expect(answer.root.identifier).toBe('root')
    } finally {
      await wire.close()
    }
  })

  it('Smix.launchApp with an explicit real driver launches and taps', async () => {
    const wire = await startFakeWire()
    try {
      const driver = await loadNodeDriver(wire.port)
      const resolver = new MockSelectorResolver()
      resolver.registerHit(encodeSelectorJson(Selector.id('root')), 'root')
      const app = await Smix.launchApp(bundleId('com.acme.app'), { driver, resolver: resolver.resolve })
      expect(app).toBeInstanceOf(App)

      await app.tap(Selector.id('root'), { timeoutMs: 2000 })
      const sent = wire.seen['/tap-by-id'] as { id?: string; lookBoundMs?: number }
      expect(sent.id).toBe('root')
      // what is left of the timeout after the tree look
      expect(sent.lookBoundMs).toBeGreaterThan(0)
      expect(sent.lookBoundMs).toBeLessThanOrEqual(2000)
    } finally {
      await wire.close()
    }
  })

  it.each(['ios', 'android'] as const)('a second fill replaces the first on %s', async (platform) => {
    const { field, routes } = oneField(platform)
    const wire = await startFakeWire(routes)
    try {
      const driver = await loadNodeDriver(wire.port)
      const resolver = new MockSelectorResolver()
      resolver.registerHit(encodeSelectorJson(Selector.id('root')), 'root')
      const app = await Smix.launchApp(bundleId('com.acme.app'), {
        driver, resolver: resolver.resolve, fillResolver: resolver.fill,
      })

      const first = await app.fill(Selector.id('root'), 'held1')
      expect(field.text).toBe('held1')
      expect(first).toMatchObject({ readOutcome: 'matched', beforeChars: 0, afterChars: 5 })

      const second = await app.fill(Selector.id('root'), 'two')
      expect(field.text).toBe('two')
      expect(second).toMatchObject({ readOutcome: 'matched', beforeChars: 5, afterChars: 3 })
    } finally {
      await wire.close()
    }
  })
})

function element(role: string, identifier: string, label: string) {
  return {
    rawType: role, role, identifier, label,
    enabled: true, selected: false, hasFocus: false, visible: true,
    bounds: { x: 20, y: 100, w: 200, h: 40 }, children: [],
  }
}

function screenOf(...children: unknown[]) {
  const bounds = { x: 0, y: 0, w: 390, h: 844 }
  return () => ({
    rawType: 'application', enabled: true, selected: false, hasFocus: false, visible: true, bounds, children,
  })
}

describe('a fill resolved by the addon', () => {
  const captionThenField = screenOf(element('staticText', 'a', 'Email'), element('textField', 'a', ''))

  // one look asks for both at once, so either can arrive first
  const look = [['/probe/tree', ''], ['/tree?hollow=@probe', '']]
  const tap = [
    ['/tap-by-id', expect.stringMatching(/^\{"id":"a","lookBoundMs":\d+\}$/)],
    ['/health', ''],
  ]

  it.each([
    [
      'ios',
      [
        ...tap,
        [
          '/fill',
          '{"selector":{"focused":true},"text":"hello","clearFirst":true,"typingFrequency":10,"readIntervalMs":100,"readBoundMs":3000,"clearBoundMs":2000,"tapped":{"identifier":"a"},"focusBoundMs":6000}',
        ],
      ],
    ],
    [
      'android',
      [
        ...tap,
        ['/clear-text', '{"clearBoundMs":2000,"tapped":{"identifier":"a"},"focusBoundMs":6000}'],
        [
          '/input-text',
          '{"text":"hello","budgetMs":25250,"method":"type","readIntervalMs":100,"readBoundMs":3000,"clearBoundMs":2000,"tapped":{"identifier":"a"},"focusBoundMs":6000}',
        ],
      ],
    ],
  ] as const)('by an identifier its caption has too sends what it always sent on %s', async (platform, requests) => {
    const wire = await startFakeWire({ ...oneField(platform).routes, '/tree': captionThenField })
    try {
      const driver = await loadNodeDriver(wire.port)
      const app = await Smix.launchApp(bundleId('com.acme.app'), { driver })
      wire.asked.length = 0
      await app.fill(Selector.id('a'), 'hello')
      expect(wire.asked.slice(0, 2).sort()).toEqual(look)
      expect(wire.asked.slice(2)).toEqual(requests)
    } finally {
      await wire.close()
    }
  })
  it('is refused before the tap for a frame whose identifier another row has', async () => {
    const twoRows = screenOf(
      element('image', 'a', 'Pears'), element('textField', '', ''), element('textField', 'a', 'Apples'),
    )
    const wire = await startFakeWire({ ...oneField('ios').routes, '/tree': twoRows })
    try {
      const driver = await loadNodeDriver(wire.port)
      const { resolver, fillResolver } = await loadNodeResolver()
      for (const given of [{}, { resolver, fillResolver }]) {
        const app = await Smix.launchApp(bundleId('com.acme.app'), { driver, ...given })
        wire.asked.length = 0
        const refused = app.fill(Selector.label('Pears'), 'hello', { timeoutMs: 30_000 })
        await expect(refused).rejects.toMatchObject({
          code: 'ELEMENT_NOT_FOUND',
          cause: 'flow',
          hint: 'give the text field an identifier that no other element carries, and fill by that identifier',
          message: expect.stringContaining('Nothing was tapped or typed'),
        })
        expect(wire.asked.sort()).toEqual(look)
      }
    } finally {
      await wire.close()
    }
  })

  it('needs a fillResolver beside a resolver of the caller', async () => {
    const wire = await startFakeWire({ ...oneField('ios').routes, '/tree': captionThenField })
    try {
      const driver = await loadNodeDriver(wire.port)
      const { resolver } = await loadNodeResolver()
      const app = await Smix.launchApp(bundleId('com.acme.app'), { driver, resolver })
      wire.asked.length = 0
      await expect(app.fill(Selector.id('a'), 'hello')).rejects.toThrow(/Pass fillResolver to Smix\.launchApp/)
      expect(wire.asked).toEqual([])
      await app.tap(Selector.id('a'))
      expect(wire.asked.at(-1)).toEqual(['/tap-by-id', expect.stringMatching(/^\{"id":"a","lookBoundMs":\d+\}$/)])
    } finally {
      await wire.close()
    }
  })
})

describe('a count of zero judged by the addon', () => {
  const node = { enabled: true, selected: false, hasFocus: false, visible: true, bounds: { x: 0, y: 0, w: 1080, h: 2400 } }
  // the tree read right after the element was found (reduced): the status
  // bar's window alone
  const statusBarOnly = () => ({
    rawType: 'android.view.WindowRoot', ...node, unreadableWindows: 0,
    children: [{
      rawType: 'android.widget.FrameLayout', ...node,
      window: { kind: 'system', package: 'com.android.systemui', focused: false },
      children: [],
    }],
  })
  const iosWithoutTheElement = screenOf(element('staticText', 'title', 'Inbox'))

  async function countZero(tree: () => unknown) {
    const wire = await startFakeWire({ '/tree': tree })
    try {
      const driver = await loadNodeDriver(wire.port)
      const app = await Smix.launchApp(bundleId('com.acme.app'), { driver })
      await app.find(Selector.id('compose_input')).toHaveCount(0, { timeoutMs: 300 })
    } finally {
      await wire.close()
    }
  }

  it('is no pass on a tree without the app', async () => {
    await expect(countZero(statusBarOnly)).rejects.toMatchObject({
      code: 'SCREEN_NOT_READ',
      message: expect.stringContaining('com.android.systemui'),
    })
    await expect(countZero(statusBarOnly)).rejects.toMatchObject({
      message: expect.stringContaining("the last look did not read the app's screen"),
    })
  })

  it('passes on an iOS tree without the element', async () => {
    await countZero(iosWithoutTheElement)
  })
})
