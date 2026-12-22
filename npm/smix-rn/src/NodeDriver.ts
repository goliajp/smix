// The seam where live driving is supplied. The real driver is the napi
// addon (`@goliapkg/smix-node`, wired in with the prebuild matrix — the C4
// axis); its `SmixNodeDriver` / `SmixNodeSession` classes satisfy these
// interfaces structurally. The mocks answer from memory so the App's
// assembly logic (snapshot -> resolve -> tapById, range checks, enter ->
// return) is unit-tested without the native addon and without a device —
// the same seam-injection pattern as SelectorResolver.
//
// Every method returns what `crates/smix-node/index.d.ts` returns; the tree
// and popups cross as JSON strings, parsed on this side.

import type { TypedRead } from '@goliapkg/smix-node'

export type { TypedRead }

/** A live driver: the stateless act + sense verbs, plus session opening. */
export type NodeDriver = {
  /** The runner looks for the element for `lookBoundMs`, whole milliseconds; zero is one look. */
  tapById(id: string, lookBoundMs: number): Promise<boolean>
  fill(text: string, tappedId: string, reads?: string, secret?: boolean): Promise<TypedRead>
  inputText(text: string, reads?: string, secret?: boolean, tappedId?: string): Promise<TypedRead>
  pressKey(key: string): Promise<void>
  swipe(direction: string): Promise<void>
  tapAtCoord(nx: number, ny: number): Promise<string>
  swipeAtCoord(fromX: number, fromY: number, toX: number, toY: number): Promise<void>
  snapshotTree(): Promise<string>
  systemPopups(): Promise<string>
  openSession(bundleId: string): Promise<NodeSession>
}

/** A handle to an open session: the lifecycle verbs. */
export interface NodeSession {
  /** Older injected drivers provide coordinate taps on the driver only. */
  tapAtCoord?(nx: number, ny: number): Promise<string>
  launchApp(): Promise<void>
  terminateApp(): Promise<void>
  relaunchApp(): Promise<void>
}

/** A recorded call: the verb name and the arguments it was given. */
export interface RecordedCall {
  readonly verb: string
  readonly args: readonly unknown[]
}

/**
 * Mock session for vitest. Records every lifecycle call; resolves them all.
 */
export class MockNodeSession implements NodeSession {
  readonly calls: RecordedCall[] = []

  async launchApp(): Promise<void> {
    this.calls.push({ verb: 'launchApp', args: [] })
  }

  async terminateApp(): Promise<void> {
    this.calls.push({ verb: 'terminateApp', args: [] })
  }

  async relaunchApp(): Promise<void> {
    this.calls.push({ verb: 'relaunchApp', args: [] })
  }
}

function nextReading(results: (TypedRead | Error)[]): TypedRead {
  const result = results.shift()
  if (result instanceof Error) throw result
  return result ?? { readOutcome: 'unread' }
}

/**
 * Mock driver for vitest. Pre-set the tree / popups JSON it returns; records
 * every call; `tapById` reports a hit by default, and throws `tapByIdResult`
 * when it is an `Error`. `openSession` hands back a
 * fresh (or supplied) MockNodeSession so lifecycle calls are inspectable.
 */
export class MockNodeDriver implements NodeDriver {
  readonly calls: RecordedCall[] = []
  treeJson =
    '{"rawType":"application","enabled":true,"selected":false,"hasFocus":false,"visible":true,"bounds":{"x":0,"y":0,"w":0,"h":0}}'
  popupsJson = '[]'
  tapByIdResult: boolean | Error = true
  readonly fillResults: (TypedRead | Error)[] = []
  readonly inputTextResults: (TypedRead | Error)[] = []
  readonly session: MockNodeSession

  constructor(session: MockNodeSession = new MockNodeSession()) {
    this.session = session
  }

  async tapById(id: string, lookBoundMs: number): Promise<boolean> {
    this.calls.push({ verb: 'tapById', args: [id, lookBoundMs] })
    if (this.tapByIdResult instanceof Error) throw this.tapByIdResult
    return this.tapByIdResult
  }

  async fill(text: string, tappedId: string, reads?: string, secret?: boolean): Promise<TypedRead> {
    this.calls.push({ verb: 'fill', args: [text, tappedId, reads, secret] })
    return nextReading(this.fillResults)
  }

  async inputText(text: string, reads?: string, secret?: boolean, tappedId?: string): Promise<TypedRead> {
    this.calls.push({ verb: 'inputText', args: [text, reads, secret, tappedId] })
    return nextReading(this.inputTextResults)
  }

  async pressKey(key: string): Promise<void> {
    this.calls.push({ verb: 'pressKey', args: [key] })
  }

  async swipe(direction: string): Promise<void> {
    this.calls.push({ verb: 'swipe', args: [direction] })
  }

  async tapAtCoord(nx: number, ny: number): Promise<string> {
    this.calls.push({ verb: 'tapAtCoord', args: [nx, ny] })
    return '{"chain":[]}'
  }

  async swipeAtCoord(fromX: number, fromY: number, toX: number, toY: number): Promise<void> {
    this.calls.push({ verb: 'swipeAtCoord', args: [fromX, fromY, toX, toY] })
  }

  async snapshotTree(): Promise<string> {
    this.calls.push({ verb: 'snapshotTree', args: [] })
    return this.treeJson
  }

  async systemPopups(): Promise<string> {
    this.calls.push({ verb: 'systemPopups', args: [] })
    return this.popupsJson
  }

  async openSession(bundleId: string): Promise<NodeSession> {
    this.calls.push({ verb: 'openSession', args: [bundleId] })
    return this.session
  }
}
