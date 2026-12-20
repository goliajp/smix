// 250ms tick over a millisecond deadline. On timeout, throws
// ExpectationFailure with the last tree's first-20 visible elements
// populated for AI agent diagnosis.

import { findById, flatten, type A11yNode } from './A11yNode.js'
import type { App } from './App.js'
import { ExpectationFailure } from './ExpectationFailure.js'
import {
  encodeSelectorJson,
  type Selector,
} from './Selector.js'
import { TARGET_LOOK_USUAL_MS } from './targetLook.js'

export const POLL_INTERVAL_MS = 250

export class Locator {
  constructor(
    public readonly app: App,
    public readonly selector: Selector,
  ) {}

  /**
   * Resolve [selector] until at least one match exists AND that match
   * is `visible=true`. Polls every 250ms until [timeoutMs] expires.
   */
  async toBeVisible(opts: { timeoutMs?: number } = {}): Promise<void> {
    return this.pollUntil({
      timeoutMs: opts.timeoutMs ?? TARGET_LOOK_USUAL_MS,
      wrongStatePredicate: node => node !== null && node.visible !== true,
      successPredicate: node => node !== null && node.visible === true,
      timeoutMessage: 'element never became visible',
    })
  }

  /**
   * Resolve [selector] until a match exists AND `text.includes(needle)`
   * on label/title/text fields.
   */
  async toContainText(text: string, opts: { timeoutMs?: number } = {}): Promise<void> {
    return this.pollUntil({
      timeoutMs: opts.timeoutMs ?? TARGET_LOOK_USUAL_MS,
      wrongStatePredicate: () => false,
      successPredicate: node =>
        node !== null && (
          node.label?.includes(text) === true ||
          node.title?.includes(text) === true ||
          node.text?.includes(text) === true
        ),
      timeoutMessage: `element text never contained "${text}"`,
    })
  }

  /**
   * Resolve [selector] until a match exists and its label equals
   * [label]. Reads the label off the snapshot node rather than the
   * labels resolver, which answers about the whole match set.
   */
  async toHaveLabel(label: string, opts: { timeoutMs?: number } = {}): Promise<void> {
    return this.pollUntil({
      timeoutMs: opts.timeoutMs ?? TARGET_LOOK_USUAL_MS,
      wrongStatePredicate: () => false,
      successPredicate: node => node !== null && node.label === label,
      timeoutMessage: `element label never equaled "${label}"`,
    })
  }

  /**
   * Resolve [selector] until the labels resolver returns exactly [n]
   * matches. Goes through the labels resolver so the count ignores any
   * index modifier — counting asks about all matches, as in Playwright.
   * A count of zero on a tree that holds no window of the app says
   * nothing: it fails `SCREEN_NOT_READ` if the last look did not read the app.
   */
  async toHaveCount(n: number, opts: { timeoutMs?: number } = {}): Promise<void> {
    const timeoutMs = opts.timeoutMs ?? TARGET_LOOK_USUAL_MS
    const deadline = Date.now() + timeoutMs
    let lastCount = 0
    let lastTree: A11yNode | null = null
    let unread: string | null = null
    const selectorJson = encodeSelectorJson(this.selector)
    while (true) {
      const last = !(Date.now() < deadline) // a NaN timeout looks once
      const tree = await this.app.snapshotTree()
      lastTree = tree
      const treeJson = JSON.stringify(tree)
      let labels: readonly string[]
      try {
        labels = await this.app.labelsResolver(treeJson, selectorJson)
      } catch (e) {
        const msg = e instanceof Error ? e.message : String(e)
        throw new ExpectationFailure({
          code: 'DRIVER_ERROR',
          message: `FFI resolveSelectorLabels raised during poll: ${msg}`,
          selectorJson,
        })
      }
      lastCount = labels.length
      unread = n === 0 && lastCount === 0 ? await this.app.screenReading(treeJson) : null
      if (lastCount === n && unread === null) return
      if (last) break
      await delay(POLL_INTERVAL_MS)
    }
    if (unread !== null) {
      throw new ExpectationFailure({
        code: 'SCREEN_NOT_READ',
        message: `expected 0 matches, but the last look did not read the app's screen: ${unread}`,
        selectorJson,
        visibleElements: lastTree !== null ? flatten(lastTree).slice(0, 20) : [],
        suggestions: ['look again once the app is in front'],
      })
    }
    throw new ExpectationFailure({
      code: 'ASSERTION_FAILED',
      message: `expected ${n} matches, last poll saw ${lastCount}`,
      selectorJson,
      visibleElements: lastTree !== null ? flatten(lastTree).slice(0, 20) : [],
      suggestions: [
        'verify the selector matches the expected count in the current tree',
        'consider extending the timeout if render is slow',
      ],
    })
  }

  /**
   * Generic 250ms poll loop. On each tick, resolve [selector] via the
   * app's runtime + resolver, then check predicates.
   *
   * - [successPredicate] returns true → return immediately
   * - [wrongStatePredicate] returns true → throw NOT_VISIBLE
   * - Otherwise, continue polling.
   *
   * On timeout, throws timeout with the last tree's first-20 nodes.
   */
  private async pollUntil(opts: {
    timeoutMs: number
    wrongStatePredicate: (node: A11yNode | null) => boolean
    successPredicate: (node: A11yNode | null) => boolean
    timeoutMessage: string
  }): Promise<void> {
    const deadline = Date.now() + opts.timeoutMs
    let lastTree: A11yNode | null = null

    while (true) {
      const last = !(Date.now() < deadline) // a NaN timeout looks once
      const tree = await this.app.snapshotTree()
      lastTree = tree
      const selectorJson = encodeSelectorJson(this.selector)
      let matches: readonly string[]
      try {
        matches = await this.app.resolver(JSON.stringify(tree), selectorJson)
      } catch (e) {
        const msg = e instanceof Error ? e.message : String(e)
        throw new ExpectationFailure({
          code: 'DRIVER_ERROR',
          message: `FFI resolveSelector raised during poll: ${msg}`,
          selectorJson,
        })
      }
      const firstId = matches[0]
      const node = firstId !== undefined ? findById(tree, firstId) : null

      if (opts.wrongStatePredicate(node)) {
        throw new ExpectationFailure({
          // toBeVisible is the only caller that supplies a firing
          // wrongStatePredicate, so this branch always means
          // "matched, but not visible".
          code: 'NOT_VISIBLE',
          message: 'element matched but predicate failed (e.g. not visible)',
          selectorJson,
          visibleElements: node !== null ? [node, ...flatten(tree).slice(0, 19)] : flatten(tree).slice(0, 20),
        })
      }
      if (opts.successPredicate(node)) return

      if (last) break
      await delay(POLL_INTERVAL_MS)
    }

    throw new ExpectationFailure({
      code: 'TIMEOUT',
      message: opts.timeoutMessage,
      selectorJson: encodeSelectorJson(this.selector),
      visibleElements: lastTree !== null ? flatten(lastTree).slice(0, 20) : [],
      suggestions: [
        'consider extending the timeout if the UI takes longer to settle',
        'verify the selector matches when manually inspected (use app.tree())',
      ],
    })
  }
}

export function delay(ms: number): Promise<void> {
  return new Promise(resolve => setTimeout(resolve, ms))
}

/**
 * Compile-time-known unimplemented surface (distinct from
 * ExpectationFailure which is runtime resolution failure).
 */
export class SmixNotImplementedError extends Error {
  constructor(public readonly stage: string, public readonly api: string) {
    super(`${api} not implemented yet (lands ${stage})`)
    this.name = 'SmixNotImplementedError'
  }
}
