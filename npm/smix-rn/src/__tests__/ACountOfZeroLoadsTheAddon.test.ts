import { describe, expect, it, vi } from 'vitest'
import { App } from '../App.js'
import { MockNodeDriver } from '../NodeDriver.js'
import { MockLabelsResolver, MockSelectorResolver } from '../SelectorResolver.js'
import { Selector } from '../Selector.js'

const asked = vi.hoisted(() => [] as string[])

// the addon's screen_unread, as loaded on its first call
vi.mock('../loadNodeDriver.js', async original => ({
  ...(await original<typeof import('../loadNodeDriver.js')>()),
  addonScreenReading: async (treeJson: string) => {
    asked.push(treeJson)
    return null
  },
}))

describe('an App built without screenReading', () => {
  it('asks the addon whether the screen was read when a count of zero first does', async () => {
    const driver = new MockNodeDriver()
    const app = new App(
      'bid',
      driver,
      driver.session,
      new MockSelectorResolver().resolve,
      new MockLabelsResolver().resolve,
    )
    await app.find(Selector.id('gone')).toHaveCount(1, { timeoutMs: 0 }).catch(() => undefined)
    expect(asked).toHaveLength(0)
    await app.find(Selector.id('gone')).toHaveCount(0, { timeoutMs: 0 })
    expect(asked).toHaveLength(1)
  })
})
