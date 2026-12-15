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
    app: new App('bid', driver, driver.session, resolver.resolve),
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
    expect(driver.calls.at(-1)?.args).toEqual(['button'])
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

describe('App.fill read-back', () => {
  const selector = Selector.id('field')

  function makeFillApp() {
    const { app, driver, resolver } = makeApp()
    resolver.registerHit(encodeSelectorJson(selector), 'resolved-field')
    return { app, driver }
  }

  it('returns void when the read matches and leaves read options unspecified by default', async () => {
    const { app, driver } = makeFillApp()
    driver.inputTextResults.push({ readOutcome: 'matched' })
    await expect(app.fill(selector, 'hello')).resolves.toBeUndefined()
    expect(driver.calls.find((c) => c.verb === 'inputText')?.args.slice(0, 3)).toEqual([
      'hello',
      undefined,
      undefined,
    ])
  })

  it('returns void when the field cannot be read', async () => {
    const { app, driver } = makeFillApp()
    driver.inputTextResults.push({ readOutcome: 'unread', why: 'no_value' })
    await expect(app.fill(selector, 'hello')).resolves.toBeUndefined()
  })

  it('rejects with the assertion failure code and message when the read differs', async () => {
    const { app, driver } = makeFillApp()
    const message = 'The field read "goodbye" after typing "hello".'
    driver.inputTextResults.push(Object.assign(new Error(message), { code: 'ASSERTION_FAILED' }))
    await expect(app.fill(selector, 'hello')).rejects.toMatchObject({
      code: 'ASSERTION_FAILED',
      message,
    })
  })

  it('forwards the expected reading and secrecy to inputText', async () => {
    const { app, driver } = makeFillApp()
    await app.fill(selector, 'hello', { reads: '', secret: true })
    expect(driver.calls.find((c) => c.verb === 'inputText')?.args.slice(0, 3)).toEqual([
      'hello',
      '',
      true,
    ])
  })

  it('passes the same nonempty id to tapById and inputText, in that order', async () => {
    const { app, driver } = makeFillApp()
    await app.fill(selector, 'hello')
    expect(driver.calls.filter((c) => c.verb === 'tapById' || c.verb === 'inputText')).toEqual([
      { verb: 'tapById', args: ['resolved-field'] },
      { verb: 'inputText', args: ['hello', undefined, undefined, 'resolved-field'] },
    ])
  })

  it('rejects with ELEMENT_NOT_FOUND when the driver refuses to type outside the tapped element', async () => {
    const { app, driver } = makeFillApp()
    const error = Object.assign(new Error('Focus was outside the tapped element.'), {
      code: 'ELEMENT_NOT_FOUND',
    })
    driver.inputTextResults.push(error)
    await expect(app.fill(selector, 'hello')).rejects.toMatchObject({ code: 'ELEMENT_NOT_FOUND' })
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
  return { driver, app: new App('bid', driver, driver.session, resolve) }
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
    expect(driver.count('inputText')).toBe(0)
  })

  it('fill waits for a field that comes late and types into it once', async () => {
    const { app, driver } = lateApp()
    await app.fill(target, 'hello', { timeoutMs: 2000 })
    expect(driver.count('snapshotTree')).toBe(3)
    expect(driver.count('tapById')).toBe(1)
    expect(driver.count('inputText')).toBe(1)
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
