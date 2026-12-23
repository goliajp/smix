import { type A11yNode, flatten } from './A11yNode.js'
import { ExpectationFailure } from './ExpectationFailure.js'
import { Locator, POLL_INTERVAL_MS, SmixNotImplementedError, delay } from './Locator.js'
import type { NodeDriver, NodeSession, TypedRead } from './NodeDriver.js'
import { type Selector, encodeSelectorJson } from './Selector.js'
import type { FillResolver, LabelsResolver, ScreenReading, SelectorResolver } from './SelectorResolver.js'
import { addonScreenReading } from './loadNodeDriver.js'
import type { SystemPopup } from './SystemPopup.js'
import { TAP_BY_ID_BOUND_MAX_MS, TARGET_LOOK_USUAL_MS } from './targetLook.js'

type KeyName =
  | 'return'
  | 'delete'
  | 'space'
  | 'tab'
  | 'escape'
  | 'arrowUp'
  | 'arrowDown'
  | 'arrowLeft'
  | 'arrowRight'
  | 'home'
  | 'lock'
  | 'volumeUp'
  | 'volumeDown'
  | 'back'
  | 'enter'

type SwipeDirection = 'up' | 'down' | 'left' | 'right'

function notActedOn(selector: Selector, message: string): ExpectationFailure {
  return new ExpectationFailure({
    code: 'ELEMENT_NOT_FOUND',
    message,
    selectorJson: encodeSelectorJson(selector),
  })
}

const NOT_TAPPED =
  'was found in the tree and the runner did not find it in its last look, also when its time past the timeout ran out after that look'

/** The failures of a tap by id thrown as the failure of the selector rather than answered `false`. */
const TAP_REFUSALS = ['NOT_VISIBLE', 'SCREEN_NOT_READ'] as const

/**
 * `driver.tapById`, an element the runner saw and could not touch, or a time
 * that ran out before any look was read, thrown as the failure of `selector`.
 */
async function tappedById(
  driver: NodeDriver,
  selector: Selector,
  id: string,
  leftMs: number,
): Promise<boolean> {
  try {
    return await driver.tapById(id, leftMs)
  } catch (e) {
    const code = (e as { code?: unknown }).code
    const refused = TAP_REFUSALS.find((c) => c === code)
    if (!(e instanceof Error) || refused === undefined) throw e
    const hint = (e as { hint?: unknown }).hint
    throw new ExpectationFailure({
      code: refused,
      message: e.message,
      selectorJson: encodeSelectorJson(selector),
      suggestions: typeof hint === 'string' ? [hint] : [],
    })
  }
}

const NO_FILL_RESOLVER =
  'fill: this App was given a resolver and no fillResolver. Pass fillResolver to Smix.launchApp or to new App: the one loadNodeResolver() returns, or your own'

/** The id to act by on a tree for a selector, both as JSON; `null` when nothing matches. */
type PickId = (treeJson: string, selectorJson: string) => Promise<string | null>

/**
 * A handle to a running app on the simulator / emulator.
 */
export class App {
  constructor(
    public readonly bundleId: string,
    /** The napi driver (act + sense); a mock in tests, the real addon in prod. */
    public readonly driver: NodeDriver,
    /** The napi session this app was launched in (lifecycle verbs). */
    public readonly session: NodeSession,
    public readonly resolver: SelectorResolver,
    /**
     * Wraps `resolve_selector_labels`, backing toHaveCount and
     * toHaveLabel. The default throws rather than guessing: there is no
     * sensible answer without a resolver, and a silent empty list would
     * read as "no matches".
     */
    public readonly labelsResolver: LabelsResolver = async () => {
      throw new Error('labelsResolver not configured; pass one to Smix.launchApp or App constructor')
    },
    /** Wraps `fill_identifier`, backing `fill` alone; without it `fill` throws. */
    public readonly fillResolver?: FillResolver,
    /**
     * Wraps `screen_unread`, backing `toHaveCount(0)` alone; without it the
     * addon is loaded when a count of zero first asks.
     */
    public readonly screenReading: ScreenReading = addonScreenReading,
  ) {}

  // ---- act methods --------------------------------------------------

  /**
   * Snapshot the tree, resolve `selector` against it with `pick`, and return
   * the id it gives. Selectors resolve to an id on this side; only the id crosses
   * the napi boundary. No match throws ELEMENT_NOT_FOUND with the visible
   * elements so the failure is AI-readable.
   */
  private async resolveFirstOrThrow(selector: Selector, pick: PickId): Promise<string> {
    const tree = await this.snapshotTree()
    const selectorJson = encodeSelectorJson(selector)
    const first = await pick(JSON.stringify(tree), selectorJson)
    if (first === null) {
      throw new ExpectationFailure({
        code: 'ELEMENT_NOT_FOUND',
        message: `no element matched selector ${selectorJson}`,
        selectorJson,
        visibleElements: flatten(tree).slice(0, 20),
      })
    }
    return first
  }

  /**
   * Looks for `selector` again while it is not there, until a look that began
   * after `timeoutMs` still misses. Any other failure ends the look. Gives the
   * id found and the whole milliseconds left of `timeoutMs`, at most the longest
   * look a tap by id is sent with.
   */
  private async lookForFirst(
    selector: Selector,
    timeoutMs: number,
    pick: PickId,
  ): Promise<{ id: string; leftMs: number }> {
    const deadline = Date.now() + timeoutMs
    while (true) {
      const last = !(Date.now() < deadline) // a NaN timeout looks once
      try {
        const id = await this.resolveFirstOrThrow(selector, pick)
        const left = deadline - Date.now()
        return { id, leftMs: left > 0 ? Math.min(Math.floor(left), TAP_BY_ID_BOUND_MAX_MS) : 0 }
      } catch (e) {
        const absent = e instanceof ExpectationFailure && e.code === 'ELEMENT_NOT_FOUND'
        if (!absent || last) throw e
      }
      await delay(POLL_INTERVAL_MS)
    }
  }

  /**
   * Tap the first match, looking for it until `timeoutMs` is over; `0` looks once.
   * The runner looks for the element it names for what is left of `timeoutMs`
   * after the tree look.
   * Throws when the element has no identifier or the runner did not tap it:
   * `NOT_VISIBLE` when the runner's last look saw it and no touch reached it,
   * `SCREEN_NOT_READ` when the runner's time ran out before any look was read.
   */
  async tap(selector: Selector, opts: { timeoutMs?: number } = {}): Promise<void> {
    const { id, leftMs } = await this.lookForFirst(
      selector,
      opts.timeoutMs ?? TARGET_LOOK_USUAL_MS,
      async (tree, wanted) => (await this.resolver(tree, wanted))[0] ?? null,
    )
    if (id === '') {
      throw notActedOn(
        selector,
        'tap: the element that matched has no identifier, and this binding taps by identifier',
      )
    }
    if (!(await tappedById(this.driver, selector, id, leftMs))) {
      throw notActedOn(selector, `tap: ${encodeSelectorJson(selector)} ${NOT_TAPPED}`)
    }
  }

  /**
   * Find the field, tap it, empty it, then type. Returns what the field read.
   * Throws when the element has no identifier, when the tap did not reach it,
   * when text was still seen in the field after clearing it, when the
   * keyboard focus was not seen in it, or when it reads other text with the
   * focus judged in it. A runner older than this SDK can type without seeing
   * the focus there: unless `focusJudged` is `in` or `inBox`, the text may
   * then have gone to another field, and the reading is not `matched`.
   *
   * The field is looked for until `timeoutMs` is over; `0` looks once. The
   * runner looks for the element it taps for what is left of `timeoutMs` after
   * the tree look. Emptying the field, typing and reading it back are not under
   * `timeoutMs`; the runner has its own limits for them.
   *
   * Pass `reads` when the field rewrites the typed text, and `secret` to keep its
   * contents out of failures.
   *
   * Throws an `Error` with `code` and `hint`, with nothing typed, when what it
   * matched neither is nor holds what smix reads as a text field and another
   * element carries the same identifier, unless the selector matched a field with that
   * identifier too.
   */
  async fill(
    selector: Selector,
    text: string,
    opts: { timeoutMs?: number; reads?: string; secret?: boolean } = {},
  ): Promise<TypedRead> {
    if (selector.data.kind === 'focused') {
      throw notActedOn(
        selector,
        'fill names a field. To type where the keyboard focus is, use inputText',
      )
    }
    const { fillResolver } = this
    if (fillResolver === undefined) throw new Error(NO_FILL_RESOLVER)
    const { id, leftMs } = await this.lookForFirst(
      selector,
      opts.timeoutMs ?? TARGET_LOOK_USUAL_MS,
      (tree, wanted) => fillResolver(tree, wanted, opts.secret ?? false),
    )
    if (id === '') {
      throw notActedOn(
        selector,
        'fill: the element that matched has no identifier, and this binding names a field by its identifier. To type where the keyboard focus is, use inputText',
      )
    }
    if (!(await tappedById(this.driver, selector, id, leftMs))) {
      const named = opts.secret ? 'the element' : encodeSelectorJson(selector)
      throw notActedOn(selector, `fill: ${named} ${NOT_TAPPED}; nothing was typed`)
    }
    return this.driver.fill(text, id, opts.reads, opts.secret)
  }

  /**
   * Type where the keyboard focus is, after what is there. Clears nothing and
   * moves no cursor. Returns what the field read.
   */
  async inputText(
    text: string,
    opts: { reads?: string; secret?: boolean } = {},
  ): Promise<TypedRead> {
    return this.driver.inputText(text, opts.reads, opts.secret)
  }

  async pressKey(key: KeyName): Promise<void> {
    await this.driver.pressKey(key === 'enter' ? 'return' : key)
  }

  /** Swipe once; the direction is the way the finger moves: 'up' brings what is below into view. */
  async swipe(direction: SwipeDirection): Promise<void> {
    await this.driver.swipe(direction)
  }

  async screenshot(): Promise<Uint8Array> {
    // No runner wire route yet — singled out to a later checkpoint (v2.md
    // decision, 2026-07-24). The blocker is the wire, not napi.
    throw new SmixNotImplementedError('wire', 'App.screenshot')
  }

  /** Tap at a normalized coordinate (0..1) — escape hatch per §9 #3. */
  async tapAtCoord(nx: number, ny: number): Promise<void> {
    if (nx < 0 || nx > 1 || ny < 0 || ny > 1) {
      throw new ExpectationFailure({
        code: 'ASSERTION_FAILED',
        message: `tapAtCoord expects normalized 0..1 coordinates, got (${nx}, ${ny})`,
      })
    }
    if (this.session.tapAtCoord) {
      await this.session.tapAtCoord(nx, ny)
      return
    }
    await this.driver.tapAtCoord(nx, ny)
  }

  /**
   * Swipe between two normalized points (0..1) — escape hatch per §9 #3,
   * authorised on the same grounds as tapAtCoord. Two points, because a
   * swipe is a path: tap's single-point shape does not describe one.
   */
  async swipeAtCoord(from: [number, number], to: [number, number]): Promise<void> {
    for (const [label, p] of [['from', from], ['to', to]] as const) {
      const [x, y] = p
      if (x < 0 || x > 1 || y < 0 || y > 1) {
        throw new ExpectationFailure({
          code: 'ASSERTION_FAILED',
          message: `swipeAtCoord expects normalized 0..1 coordinates, got ${label}=(${x}, ${y})`,
        })
      }
    }
    await this.driver.swipeAtCoord(from[0], from[1], to[0], to[1])
  }

  async terminate(): Promise<void> {
    await this.session.terminateApp()
  }

  async relaunch(): Promise<void> {
    await this.session.relaunchApp()
  }

  async launchFresh(_opts: {
    clearState?: boolean
    clearKeychain?: boolean
    appPath?: string
  } = {}): Promise<void> {
    // Clearing state / installing an appPath is host-side (simctl), with no
    // runner wire — singled out to a later checkpoint. The blocker is the
    // host, not napi.
    throw new SmixNotImplementedError('host', 'App.launchFresh')
  }

  // ---- sense methods ------------------------------------------------

  find(selector: Selector): Locator {
    return new Locator(this, selector)
  }

  /** Read the root from the native perception result or an injected bare tree. */
  async snapshotTree(): Promise<A11yNode> {
    const tree: A11yNode | { root: A11yNode } = JSON.parse(await this.driver.snapshotTree())
    return 'root' in tree ? tree.root : tree
  }

  async tree(): Promise<A11yNode> {
    return this.snapshotTree()
  }

  async systemPopups(): Promise<SystemPopup[]> {
    return JSON.parse(await this.driver.systemPopups()) as SystemPopup[]
  }

  async openUrl(_url: string): Promise<void> {
    // No runner wire route yet — singled out to a later checkpoint. The
    // blocker is the wire, not napi.
    throw new SmixNotImplementedError('wire', 'App.openUrl')
  }
}

export { SmixNotImplementedError }
