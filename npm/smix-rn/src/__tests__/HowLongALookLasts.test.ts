import { describe, expect, it } from 'vitest'
import { App } from '../App.js'
import { ExpectationFailure } from '../ExpectationFailure.js'
import { MockNodeDriver } from '../NodeDriver.js'
import { Selector } from '../Selector.js'
import { TAP_BY_ID_BOUND_MAX_MS } from '../targetLook.js'

const target = Selector.id('late')
const TIMEOUT_MS = 300

/** A screen whose `late` is there from the `from`th read; the first read takes `firstTakesMs`. */
class Screen extends MockNodeDriver {
  constructor(
    private readonly from: number,
    private readonly firstTakesMs = 0,
  ) {
    super()
  }

  get reads(): number {
    return this.count('snapshotTree')
  }

  count(verb: string): number {
    return this.calls.filter((c) => c.verb === verb).length
  }

  override async snapshotTree(): Promise<string> {
    const bare = await super.snapshotTree()
    const read = this.reads
    if (read === 1) await new Promise((done) => setTimeout(done, this.firstTakesMs))
    return read < this.from ? bare : JSON.stringify({ ...JSON.parse(bare), identifier: 'late' })
  }
}

function appOn(driver: Screen): App {
  const resolve = async (treeJson: string) =>
    JSON.parse(treeJson).identifier === 'late' ? ['late'] : []
  return new App('bid', driver, driver.session, resolve, resolve)
}

const looks: [string, string, (app: App, timeoutMs: number) => Promise<void>][] = [
  ['App.tap', 'ELEMENT_NOT_FOUND', (app, timeoutMs) => app.tap(target, { timeoutMs })],
  ['Locator.toBeVisible', 'TIMEOUT', (app, timeoutMs) => app.find(target).toBeVisible({ timeoutMs })],
  ['Locator.toHaveCount', 'ASSERTION_FAILED', (app, timeoutMs) => app.find(target).toHaveCount(1, { timeoutMs })],
]

describe.each(looks)('%s', (_, code, look) => {
  const isItsFailure = (e: unknown) => e instanceof ExpectationFailure && e.code === code

  it('looks again after a look that outlasted the timeout', async () => {
    const screen = new Screen(2, TIMEOUT_MS + 100)
    await look(appOn(screen), TIMEOUT_MS)
    expect(screen.reads).toBe(2)
  })

  it.each([0, -1000, Number.NaN])('looks once with a timeout of %d', async (timeoutMs) => {
    const screen = new Screen(Infinity)
    await expect(look(appOn(screen), timeoutMs)).rejects.toSatisfy(isItsFailure)
    expect(screen.reads).toBe(1)
  })

  it('gives up on a target that never comes', async () => {
    const screen = new Screen(Infinity)
    const began = performance.now()
    await expect(look(appOn(screen), TIMEOUT_MS)).rejects.toSatisfy(isItsFailure)
    const took = performance.now() - began
    expect(screen.reads).toBeGreaterThan(1)
    expect(screen.count('tapById')).toBe(0)
    expect(took).toBeLessThan(3000)
  })
})

describe.each([
  ['App.tap', (app: App, opts: { timeoutMs?: number }) => app.tap(target, opts)],
  ['App.fill', (app: App, opts: { timeoutMs?: number }) => app.fill(target, 'hello', opts).then(() => {})],
] as const)('%s tells the runner what is left of its timeout after the tree look', (_, act) => {
  async function boundGiven(timeoutMs: number | undefined, treeTakesMs: number): Promise<number> {
    const screen = new Screen(1, treeTakesMs)
    const resolve = async (treeJson: string) =>
      JSON.parse(treeJson).identifier === 'late' ? ['late'] : []
    const fill = async (treeJson: string) => (JSON.parse(treeJson).identifier === 'late' ? 'late' : null)
    await act(new App('bid', screen, screen.session, resolve, resolve, fill), timeoutMs === undefined ? {} : { timeoutMs })
    const taps = screen.calls.filter((c) => c.verb === 'tapById')
    expect(taps.map((c) => c.args[0])).toEqual(['late'])
    return taps[0]?.args[1] as number
  }

  it('gives what is left after a tree look that took part of it', async () => {
    const began = Date.now()
    const bound = await boundGiven(2000, 1200)
    const took = Date.now() - began
    // no less than was left when the call had been made, however busy the machine
    expect(bound).toBeGreaterThanOrEqual(2000 - took)
    // a timer can fire a millisecond before the clock says it is due
    expect(bound).toBeLessThanOrEqual(801)
  })

  it('gives zero after a tree look that took all of it', async () => {
    // a timer can fire a millisecond before the clock says it is due
    expect(await boundGiven(2000, 2005)).toBe(0)
  })

  it('gives zero with a timeout of zero', async () => {
    expect(await boundGiven(0, 0)).toBe(0)
  })

  it.each([Infinity, 2 ** 32 + 1000, Number.MAX_VALUE])(
    'gives the longest look the runner takes with a timeout of %d',
    async (timeoutMs) => {
      expect(await boundGiven(timeoutMs, 0)).toBe(TAP_BY_ID_BOUND_MAX_MS)
    },
  )

  it('gives what is left of the usual look with no timeout', async () => {
    const bound = await boundGiven(undefined, 0)
    expect(bound).toBeGreaterThan(0)
    expect(bound).toBeLessThanOrEqual(5000)
  })
})
