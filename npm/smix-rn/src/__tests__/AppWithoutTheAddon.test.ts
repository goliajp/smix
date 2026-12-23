import { describe, expect, it, vi } from 'vitest'
import { App } from '../App.js'
import { MockNodeDriver } from '../NodeDriver.js'
import { MockLabelsResolver, MockSelectorResolver } from '../SelectorResolver.js'
import { Selector, encodeSelectorJson } from '../Selector.js'
import { Smix, bundleId } from '../Smix.js'

// a platform with no prebuilt addon: every import of it fails
vi.mock('@goliapkg/smix-node', () => {
  throw new Error('no prebuilt addon for this platform')
})

async function launched(screenReading?: (treeJson: string) => Promise<string | null>): Promise<App> {
  const driver = new MockNodeDriver()
  const resolver = new MockSelectorResolver()
  resolver.registerHit(encodeSelectorJson(Selector.id('ok')), 'ok')
  const labels = new MockLabelsResolver()
  labels.registerLabels(encodeSelectorJson(Selector.id('ok')), ['OK'])
  return Smix.launchApp(bundleId('com.acme.app'), {
    driver,
    resolver: resolver.resolve,
    labelsResolver: labels.resolve,
    ...(screenReading === undefined ? {} : { screenReading }),
  })
}

describe('an App given its resolvers needs no addon', () => {
  it('launches, taps and counts what is there', async () => {
    const app = await launched()
    await app.tap(Selector.id('ok'))
    await app.find(Selector.id('ok')).toHaveCount(1, { timeoutMs: 0 })
  })

  it('needs the addon or screenReading for a count of zero', async () => {
    const app = await launched()
    await expect(app.find(Selector.id('gone')).toHaveCount(0, { timeoutMs: 0 })).rejects.toThrow()
    const given = await launched(async () => null)
    await given.find(Selector.id('gone')).toHaveCount(0, { timeoutMs: 0 })
  })
})
