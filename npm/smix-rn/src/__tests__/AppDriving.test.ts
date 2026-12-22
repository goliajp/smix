import { describe, expect, it, vi } from 'vitest'
import { App } from '../App.js'
import { MockNodeDriver, MockNodeSession } from '../NodeDriver.js'
import { MockSelectorResolver } from '../SelectorResolver.js'
import { Selector, encodeSelectorJson } from '../Selector.js'
import { Smix, bundleId } from '../Smix.js'
import { ExpectationFailure } from '../ExpectationFailure.js'

function makeApp(driver = new MockNodeDriver(), resolver = new MockSelectorResolver()) {
  return {
    driver,
    resolver,
    app: new App('bid', driver, driver.session, resolver.resolve, undefined, resolver.fill),
  }
}

describe('App live sense (C3)', () => {
  it('snapshotTree returns the parsed tree from the driver', async () => {
    const driver = new MockNodeDriver()
    driver.treeJson = '{"rawType":"application","identifier":"root","enabled":true,"selected":false,"hasFocus":false,"visible":true,"bounds":{"x":0,"y":0,"w":0,"h":0}}'
    const { app } = makeApp(driver)
    const tree = await app.snapshotTree()
    expect(tree.identifier).toBe('root')
    expect((await app.tree()).identifier).toBe('root')
  })

  it('uses the native perception root for snapshots and selector resolution', async () => {
    const driver = new MockNodeDriver()
    const resolve = vi.fn(async () => ['button'])
    const app = new App('bid', driver, driver.session, resolve)
    const root = JSON.parse(driver.treeJson)
    driver.treeJson = JSON.stringify({ source: 'a11y', root })
    const selector = Selector.id('button')
    expect(await app.snapshotTree()).toEqual(root)
    await app.tap(selector)
    expect(resolve).toHaveBeenCalledExactlyOnceWith(JSON.stringify(root), encodeSelectorJson(selector))
    expect(driver.calls.at(-1)?.args).toEqual(['button', expect.any(Number)])
  })

  it('systemPopups returns the wire SystemPopup list', async () => {
    const driver = new MockNodeDriver()
    driver.popupsJson = '[{"id":"p1","type":"alert","source":"SpringBoard","title":"","body":"","buttons":[]}]'
    const { app } = makeApp(driver)
    const popups = await app.systemPopups()
    expect(popups).toHaveLength(1)
    expect(popups[0]?.id).toBe('p1')
    expect(popups[0]?.type).toBe('alert')
  })
})

describe('App act verbs (C3)', () => {
  it('tap resolves the selector to an id and taps it', async () => {
    const { app, driver, resolver } = makeApp()
    resolver.registerHit(encodeSelectorJson(Selector.id('btn-ok')), 'btn-ok')
    await app.tap(Selector.id('btn-ok'))
    expect(driver.calls.find((c) => c.verb === 'tapById')?.args[0]).toBe('btn-ok')
  })

  it('tap throws ELEMENT_NOT_FOUND with visibleElements when nothing resolves', async () => {
    const { app } = makeApp()
    await expect(app.tap(Selector.id('missing'), { timeoutMs: 0 })).rejects.toSatisfy(
      (e: unknown) =>
        e instanceof ExpectationFailure &&
        e.code === 'ELEMENT_NOT_FOUND' &&
        e.visibleElements.length > 0,
    )
  })

  it('tap refuses an element without an identifier before the tap', async () => {
    const { app, driver, resolver } = makeApp()
    resolver.registerHit(encodeSelectorJson(Selector.label('Submit')), '')
    await expect(app.tap(Selector.label('Submit'))).rejects.toMatchObject({
      name: 'ExpectationFailure',
      code: 'ELEMENT_NOT_FOUND',
      message: 'tap: the element that matched has no identifier, and this binding taps by identifier',
      selectorJson: '{"label":"Submit"}',
    })
    expect(driver.calls.map((c) => c.verb)).toEqual(['snapshotTree'])
  })

  it('tap rejects when the runner did not tap the element', async () => {
    const { app, driver, resolver } = makeApp()
    resolver.registerHit(encodeSelectorJson(Selector.id('btn-ok')), 'btn-ok')
    driver.tapByIdResult = false
    await expect(app.tap(Selector.id('btn-ok'))).rejects.toMatchObject({
      name: 'ExpectationFailure',
      code: 'ELEMENT_NOT_FOUND',
      message: 'tap: {"id":"btn-ok"} was found in the tree and the runner did not find it in its last look, also when its time past the timeout ran out after that look',
      selectorJson: '{"id":"btn-ok"}',
    })
  })

  it('tap and fill reject NOT_VISIBLE when the runner saw the element and could not touch it', async () => {
    const message = 'tap_by_id: saw id="btn-ok", not hittable after 5012 ms'
    for (const act of [
      (app: App) => app.tap(Selector.id('btn-ok')),
      (app: App) => app.fill(Selector.id('btn-ok'), 'x'),
    ]) {
      const { app, driver, resolver } = makeApp()
      resolver.registerHit(encodeSelectorJson(Selector.id('btn-ok')), 'btn-ok')
      driver.tapByIdResult = Object.assign(new Error(message), { code: 'NOT_VISIBLE', hint: 'wait' })
      await expect(act(app)).rejects.toMatchObject({
        name: 'ExpectationFailure',
        code: 'NOT_VISIBLE',
        message,
        selectorJson: '{"id":"btn-ok"}',
        suggestions: ['wait'],
      })
      expect(driver.calls.filter((c) => c.verb === 'fill')).toEqual([])
    }
  })

  it('tap and fill reject SCREEN_NOT_READ when the time ran out before any look was read', async () => {
    const message =
      'tap_by_id: could not tell whether id="btn-ok" is there, nothing pressed: the time past the bound ran out after 19100 ms before a look was read'
    for (const act of [
      (app: App) => app.tap(Selector.id('btn-ok')),
      (app: App) => app.fill(Selector.id('btn-ok'), 'x'),
    ]) {
      const { app, driver, resolver } = makeApp()
      resolver.registerHit(encodeSelectorJson(Selector.id('btn-ok')), 'btn-ok')
      driver.tapByIdResult = Object.assign(new Error(message), { code: 'SCREEN_NOT_READ', hint: 'longer' })
      await expect(act(app)).rejects.toMatchObject({
        name: 'ExpectationFailure',
        code: 'SCREEN_NOT_READ',
        message,
        suggestions: ['longer'],
      })
      expect(driver.calls.filter((c) => c.verb === 'fill')).toEqual([])
    }
  })

  it('a tap that fails another way rejects with what the driver threw', async () => {
    const { app, driver, resolver } = makeApp()
    resolver.registerHit(encodeSelectorJson(Selector.id('btn-ok')), 'btn-ok')
    const thrown = Object.assign(new Error('gone'), { code: 'DRIVER_ERROR' })
    driver.tapByIdResult = thrown
    await expect(app.tap(Selector.id('btn-ok'))).rejects.toBe(thrown)
  })

  it('pressKey maps enter to return and passes others through', async () => {
    const { app, driver } = makeApp()
    await app.pressKey('enter')
    await app.pressKey('escape')
    const keys = driver.calls.filter((c) => c.verb === 'pressKey').map((c) => c.args[0])
    expect(keys).toEqual(['return', 'escape'])
  })

  // a television's refusal of a swipe tells a TypeScript caller to write
  // app.pressKey('arrowDown'); the type check is what compiles these
  it('pressKey takes the arrow a refusal names and sends it as it is', async () => {
    const { app, driver } = makeApp()
    await app.pressKey('arrowUp')
    await app.pressKey('arrowDown')
    await app.pressKey('arrowLeft')
    await app.pressKey('arrowRight')
    const keys = driver.calls.filter((c) => c.verb === 'pressKey').map((c) => c.args[0])
    expect(keys).toEqual(['arrowUp', 'arrowDown', 'arrowLeft', 'arrowRight'])
  })

  it('pressKey takes the device buttons', async () => {
    const { app, driver } = makeApp()
    await app.pressKey('home')
    await app.pressKey('lock')
    await app.pressKey('volumeUp')
    await app.pressKey('volumeDown')
    await app.pressKey('back')
    const keys = driver.calls.filter((c) => c.verb === 'pressKey').map((c) => c.args[0])
    expect(keys).toEqual(['home', 'lock', 'volumeUp', 'volumeDown', 'back'])
  })

  it('swipe passes the direction through', async () => {
    const { app, driver } = makeApp()
    await app.swipe('up')
    expect(driver.calls.find((c) => c.verb === 'swipe')?.args[0]).toBe('up')
  })

  it('tapAtCoord range-checks then taps', async () => {
    const { app, driver } = makeApp()
    await expect(app.tapAtCoord(1.5, 0.5)).rejects.toSatisfy(
      (e: unknown) => e instanceof ExpectationFailure && e.code === 'ASSERTION_FAILED',
    )
    await app.tapAtCoord(0.5, 0.5)
    expect(driver.calls.find((c) => c.verb === 'tapAtCoord')?.args).toEqual([0.5, 0.5])
  })

  it('taps through the bound session when available', async () => {
    const tapAtCoord = vi.fn(async () => '{}')
    const driver = new MockNodeDriver(Object.assign(new MockNodeSession(), { tapAtCoord }))
    await makeApp(driver).app.tapAtCoord(0.25, 0.75)
    expect(tapAtCoord).toHaveBeenCalledExactlyOnceWith(0.25, 0.75)
    expect(driver.calls).toHaveLength(0)
  })

  it('terminate and relaunch fire on the session', async () => {
    const { app, driver } = makeApp()
    await app.terminate()
    await app.relaunch()
    const verbs = driver.session.calls.map((c) => c.verb)
    expect(verbs).toEqual(['terminateApp', 'relaunchApp'])
  })
})

describe('App.fill', () => {
  const selector = Selector.id('field')

  function makeFillApp(id = 'resolved-field') {
    const { app, driver, resolver } = makeApp()
    resolver.registerHit(encodeSelectorJson(selector), id)
    return { app, driver }
  }

  it('returns the reading the driver answers', async () => {
    const { app, driver } = makeFillApp()
    const matched = { readOutcome: 'matched', beforeChars: 7, afterChars: 5 }
    const unread = { readOutcome: 'unread', why: 'no_value' }
    driver.fillResults.push(matched, unread)
    await expect(app.fill(selector, 'hello')).resolves.toEqual(matched)
    await expect(app.fill(selector, 'hello')).resolves.toEqual(unread)
  })

  it('rejects with the assertion failure code and message when the read differs', async () => {
    const { app, driver } = makeFillApp()
    const message = 'The field read "goodbye" after typing "hello".'
    driver.fillResults.push(Object.assign(new Error(message), { code: 'ASSERTION_FAILED' }))
    await expect(app.fill(selector, 'hello')).rejects.toMatchObject({
      code: 'ASSERTION_FAILED',
      message,
    })
  })

  it('forwards the expected reading and secrecy', async () => {
    const { app, driver } = makeFillApp()
    await app.fill(selector, 'hello', { reads: '', secret: true })
    expect(driver.calls.at(-1)).toEqual({
      verb: 'fill',
      args: ['hello', 'resolved-field', '', true],
    })
  })

  it('taps the id it then fills, and asks for nothing else', async () => {
    const { app, driver } = makeFillApp()
    await app.fill(selector, 'hello')
    expect(driver.calls).toEqual([
      { verb: 'snapshotTree', args: [] },
      { verb: 'tapById', args: ['resolved-field', expect.any(Number)] },
      { verb: 'fill', args: ['hello', 'resolved-field', undefined, undefined] },
    ])
  })

  it('rejects with ELEMENT_NOT_FOUND when the driver saw no focus in the element', async () => {
    const { app, driver } = makeFillApp()
    const error = Object.assign(new Error('Focus was outside the tapped element.'), {
      code: 'ELEMENT_NOT_FOUND',
    })
    driver.fillResults.push(error)
    await expect(app.fill(selector, 'hello')).rejects.toMatchObject({ code: 'ELEMENT_NOT_FOUND' })
  })

  it('refuses the focused selector before any request', async () => {
    const { app, driver } = makeFillApp()
    await expect(app.fill(Selector.focused(), 'hello')).rejects.toMatchObject({
      name: 'ExpectationFailure',
      code: 'ELEMENT_NOT_FOUND',
      message: 'fill names a field. To type where the keyboard focus is, use inputText',
      selectorJson: '{"focused":true}',
    })
    expect(driver.calls).toEqual([])
  })

  it('refuses an element without an identifier before the tap', async () => {
    const { app, driver } = makeFillApp('')
    await expect(app.fill(selector, 'hello')).rejects.toMatchObject({
      name: 'ExpectationFailure',
      code: 'ELEMENT_NOT_FOUND',
      message:
        'fill: the element that matched has no identifier, and this binding names a field by its identifier. To type where the keyboard focus is, use inputText',
      selectorJson: '{"id":"field"}',
    })
    expect(driver.calls.map((c) => c.verb)).toEqual(['snapshotTree'])
  })

  it('leaves the selector out of the message of a secret fill', async () => {
    const { app, driver } = makeFillApp()
    driver.tapByIdResult = false
    await expect(app.fill(selector, 'hello', { secret: true })).rejects.toMatchObject({
      message:
        'fill: the element was found in the tree and the runner did not find it in its last look, also when its time past the timeout ran out after that look; nothing was typed',
    })
  })

  it('fills nothing when the runner did not tap the element', async () => {
    const { app, driver } = makeFillApp()
    driver.tapByIdResult = false
    await expect(app.fill(selector, 'hello')).rejects.toMatchObject({
      name: 'ExpectationFailure',
      code: 'ELEMENT_NOT_FOUND',
      message:
        'fill: {"id":"field"} was found in the tree and the runner did not find it in its last look, also when its time past the timeout ran out after that look; nothing was typed',
      selectorJson: '{"id":"field"}',
    })
    expect(driver.calls.map((c) => c.verb)).toEqual(['snapshotTree', 'tapById'])
  })
})

describe('App.fill and its fill resolver', () => {
  const selector = Selector.label('Pears')
  const missing =
    'fill: this App was given a resolver and no fillResolver. Pass fillResolver to Smix.launchApp or to new App: the one loadNodeResolver() returns, or your own'

  it('lets its refusal through at the first look, with nothing tapped or typed', async () => {
    const driver = new MockNodeDriver()
    const refusal = Object.assign(new Error('refused'), { code: 'ELEMENT_NOT_FOUND' })
    const refuse = vi.fn(async () => {
      throw refusal
    })
    const resolver = new MockSelectorResolver()
    const app = new App('bid', driver, driver.session, resolver.resolve, undefined, refuse)
    await expect(app.fill(selector, 'hello', { timeoutMs: 30_000, secret: true })).rejects.toBe(refusal)
    expect(driver.calls.map((c) => c.verb)).toEqual(['snapshotTree'])
    expect(refuse).toHaveBeenCalledExactlyOnceWith(
      JSON.stringify(JSON.parse(driver.treeJson)), encodeSelectorJson(selector), true,
    )
    expect(resolver.calls).toEqual([])
  })

  it('says what to pass when there is none, on a fill alone', async () => {
    const driver = new MockNodeDriver()
    const resolver = new MockSelectorResolver()
    resolver.registerHit(encodeSelectorJson(selector), 'a')
    const app = new App('bid', driver, driver.session, resolver.resolve)
    await expect(app.fill(selector, 'hello')).rejects.toThrow(new Error(missing))
    await expect(app.fill(Selector.focused(), 'hello')).rejects.toBeInstanceOf(ExpectationFailure)
    expect(driver.calls).toEqual([])
    await app.tap(selector)
    await app.inputText('hello')
    expect(driver.calls.map((c) => c.verb)).toEqual(['snapshotTree', 'tapById', 'inputText'])
  })
})

describe('App.inputText', () => {
  it('types with no element named and returns the reading', async () => {
    const { app, driver } = makeApp()
    const matched = { readOutcome: 'matched', beforeChars: 5, afterChars: 10 }
    driver.inputTextResults.push(matched)
    await expect(app.inputText('-more', { reads: 'HELD-MORE', secret: true })).resolves.toEqual(matched)
    await app.inputText('-more')
    expect(driver.calls).toEqual([
      { verb: 'inputText', args: ['-more', 'HELD-MORE', true, undefined] },
      { verb: 'inputText', args: ['-more', undefined, undefined, undefined] },
    ])
  })
})

/** A screen that shows `late` from the third time it is read. */
class LateDriver extends MockNodeDriver {
  override async snapshotTree(): Promise<string> {
    const bare = await super.snapshotTree()
    return this.count('snapshotTree') < 3
      ? bare
      : JSON.stringify({ ...JSON.parse(bare), identifier: 'late' })
  }

  count(verb: string): number {
    return this.calls.filter((c) => c.verb === verb).length
  }
}

function lateApp() {
  const driver = new LateDriver()
  const resolve = async (treeJson: string) =>
    JSON.parse(treeJson).identifier === 'late' ? ['late'] : []
  const fill = async (treeJson: string) => (await resolve(treeJson))[0] ?? null
  return { driver, app: new App('bid', driver, driver.session, resolve, undefined, fill) }
}

const isNotFound = (e: unknown) => e instanceof ExpectationFailure && e.code === 'ELEMENT_NOT_FOUND'

describe('App.tap and App.fill look as long as they are told', () => {
  const target = Selector.id('late')

  it('tap with 0 looks once and taps nothing', async () => {
    const { app, driver } = lateApp()
    await expect(app.tap(target, { timeoutMs: 0 })).rejects.toSatisfy(isNotFound)
    expect(driver.count('snapshotTree')).toBe(1)
    expect(driver.count('tapById')).toBe(0)
  })

  it('tap waits for a target that comes late and taps it once', async () => {
    const { app, driver } = lateApp()
    await app.tap(target, { timeoutMs: 2000 })
    expect(driver.count('snapshotTree')).toBe(3)
    expect(driver.count('tapById')).toBe(1)
  })

  it('fill with 0 looks once and types nothing', async () => {
    const { app, driver } = lateApp()
    await expect(app.fill(target, 'hello', { timeoutMs: 0 })).rejects.toSatisfy(isNotFound)
    expect(driver.count('snapshotTree')).toBe(1)
    expect(driver.count('tapById')).toBe(0)
    expect(driver.count('fill')).toBe(0)
  })

  it('fill waits for a field that comes late and types into it once', async () => {
    const { app, driver } = lateApp()
    await app.fill(target, 'hello', { timeoutMs: 2000 })
    expect(driver.count('snapshotTree')).toBe(3)
    expect(driver.count('tapById')).toBe(1)
    expect(driver.count('fill')).toBe(1)
  })

  it('a failure that is not a missing element ends the look', async () => {
    const driver = new LateDriver()
    const resolve = async () => {
      throw new Error('resolver raised')
    }
    const app = new App('bid', driver, driver.session, resolve)
    await expect(app.tap(target, { timeoutMs: 2000 })).rejects.toThrow('resolver raised')
    expect(driver.count('snapshotTree')).toBe(1)
  })
})

describe('Smix.launchApp (C3 entry)', () => {
  it('opens a session, launches, and returns a wired App', async () => {
    const driver = new MockNodeDriver()
    const resolver = new MockSelectorResolver()
    const app = await Smix.launchApp(bundleId('com.acme.app'), { driver, resolver: resolver.resolve })
    expect(app).toBeInstanceOf(App)
    expect(driver.calls.find((c) => c.verb === 'openSession')?.args[0]).toBe('com.acme.app')
    expect(driver.session.calls.filter((c) => c.verb === 'launchApp')).toHaveLength(1)
  })
})
