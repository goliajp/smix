// The entry point. Launching an app opens a napi session on the driver,
// launches the app in it, and hands back a wired App. `appPath` targets need
// a host-side install (no runner wire), so they throw a clear host-side error
// rather than pretending; the bundleId path is the golden path.

import { App } from './App.js'
import { loadNodeDriver, loadNodeResolver } from './loadNodeDriver.js'
import { SmixNotImplementedError } from './Locator.js'
import type { NodeDriver } from './NodeDriver.js'
import type { FillResolver, LabelsResolver, ScreenReading, SelectorResolver } from './SelectorResolver.js'

export type AppTarget =
  | { kind: 'bundleId'; value: string }
  | { kind: 'appPath'; path: string }

export const bundleId = (value: string): AppTarget => ({ kind: 'bundleId', value })
export const appPath = (path: string): AppTarget => ({ kind: 'appPath', path })

/**
 * Top-level entry. Opens a session bound to the target's bundle id, launches
 * its app, and returns an [App] handle. Everything defaults to the real napi
 * addon: the driver drives through it and the resolver resolves host-side
 * through it (like the Swift / Kotlin SDKs through UniFFI). Inject `driver`,
 * `resolver`, `labelsResolver` or `fillResolver` for tests or a custom
 * transport — `smix.launchApp(bundleId('com.acme.app'))` alone is the golden
 * path. A caller who passes `resolver` and fills passes `fillResolver` too;
 * one who passes both resolvers and asks `toHaveCount(0)` passes
 * `screenReading`, or the addon is loaded then.
 */
export const Smix = {
  async launchApp(
    target: AppTarget,
    options?: {
      driver?: NodeDriver
      resolver?: SelectorResolver
      labelsResolver?: LabelsResolver
      fillResolver?: FillResolver
      screenReading?: ScreenReading
    },
  ): Promise<App> {
    if (target.kind !== 'bundleId') {
      throw new SmixNotImplementedError('host', 'Smix.launchApp(appPath)')
    }
    const driver = options?.driver ?? (await loadNodeDriver())
    let resolver = options?.resolver
    let labelsResolver = options?.labelsResolver
    let fillResolver = options?.fillResolver
    let screenReading = options?.screenReading
    // the addon is loaded here only for a resolver not given; screen_unread
    // alone is loaded when a count of zero first asks
    if (resolver === undefined || labelsResolver === undefined) {
      const node = await loadNodeResolver()
      screenReading = screenReading ?? node.screenReading
      if (resolver === undefined) fillResolver = fillResolver ?? node.fillResolver
      resolver = resolver ?? node.resolver
      labelsResolver = labelsResolver ?? node.labelsResolver
    }
    const session = await driver.openSession(target.value)
    await session.launchApp()
    return new App(target.value, driver, session, resolver, labelsResolver, fillResolver, screenReading)
  },
} as const

export { SmixNotImplementedError }
