import { test } from 'node:test'
import assert from 'node:assert'
import { fillIdentifier, resolveSelector, resolveSelectorCount, resolveSelectorLabels, screenUnread } from '../index.js'

const TREE = JSON.stringify({
  rawType: 'application',
  enabled: true, selected: false, hasFocus: false, visible: true,
  bounds: { x: 0, y: 0, w: 0, h: 0 },
  children: [
    // role is what the resolver matches (the runner populates it via
    // derive_roles from rawType before serializing); a real tree carries it.
    { rawType: 'button', role: 'button', identifier: 'btn-ok', label: 'OK', enabled: true, selected: false, hasFocus: false, visible: true, bounds: { x: 0, y: 0, w: 10, h: 10 }, children: [] },
    { rawType: 'button', role: 'button', identifier: 'btn-cancel', label: 'Cancel', enabled: true, selected: false, hasFocus: false, visible: true, bounds: { x: 0, y: 0, w: 10, h: 10 }, children: [] },
  ],
})

test('resolveSelector returns the matching id (host-side, no wire)', () => {
  assert.deepStrictEqual(resolveSelector(TREE, '{"id":"btn-ok"}'), ['btn-ok'])
  assert.deepStrictEqual(resolveSelector(TREE, '{"id":"nope"}'), [])
})

test('resolveSelectorCount + labels', () => {
  assert.strictEqual(resolveSelectorCount(TREE, '{"role":"button"}'), 2)
  assert.deepStrictEqual(resolveSelectorLabels(TREE, '{"id":"btn-ok"}'), ['OK'])
})

test('invalid JSON throws a clear error', () => {
  assert.throws(() => resolveSelector('not json', '{}'), /invalid tree JSON/)
})

test('an invalid selector throws a clear error', () => {
  assert.throws(() => resolveSelector(TREE, '{bad'), /invalid selector JSON/)
})

test('index picks one identifier and preserves the full count and label set', () => {
  const selector = '{"role":"button","nth":1}'
  assert.deepStrictEqual(resolveSelector(TREE, selector), ['btn-cancel'])
  assert.strictEqual(resolveSelectorCount(TREE, selector), 2)
  assert.deepStrictEqual(resolveSelectorLabels(TREE, selector), ['OK', 'Cancel'])
  assert.deepStrictEqual(resolveSelector(TREE, '{"role":"button","nth":5}'), [])
})

// a frame "a" beside its nameless input, and another row whose input is "a"
const row = (role, identifier, label) => ({ rawType: role, role, identifier, label, enabled: true, selected: false, hasFocus: false, visible: true, bounds: { x: 0, y: 0, w: 10, h: 10 }, children: [] })
const TWO_ROWS = JSON.stringify({
  ...JSON.parse(TREE),
  children: [row('image', 'a', 'Pears'), row('textField', '', ''), row('textField', 'a', 'Apples')],
})

test('fillIdentifier throws an Error with code, cause and hint for a frame whose identifier another field has', () => {
  let err
  try {
    fillIdentifier(TWO_ROWS, '{"label":"Pears"}', false)
  } catch (e) {
    err = e
  }
  assert.ok(err instanceof Error)
  assert.match(err.message, /matched an element smix does not read as a text field, and another element carries its identifier "a" too/)
  assert.match(err.message, /Nothing was tapped or typed/)
  assert.match(err.message, /Apples/)
  assert.strictEqual(err.code, 'ELEMENT_NOT_FOUND')
  assert.strictEqual(err.cause, 'flow')
  assert.strictEqual(err.hint, 'give the text field an identifier that no other element carries, and fill by that identifier')
})

test('fillIdentifier shows no selector and no screen for a secret', () => {
  assert.throws(() => fillIdentifier(TWO_ROWS, '{"label":"Pears"}', true), (e) => {
    assert.match(e.message, /fill: the selector matched an element/)
    assert.doesNotMatch(e.message, /Pears|Apples/)
    return true
  })
})

test('fillIdentifier gives the first identifier, an empty one, or null for a miss', () => {
  assert.strictEqual(fillIdentifier(TWO_ROWS, '{"label":"Apples"}', false), 'a')
  assert.strictEqual(fillIdentifier(TREE, '{"role":"button"}', false), 'btn-ok')
  assert.strictEqual(fillIdentifier(TWO_ROWS, '{"role":"textField"}', false), '')
  assert.strictEqual(fillIdentifier(TWO_ROWS, '{"id":"b"}', false), null)
  assert.throws(() => fillIdentifier('not json', '{}', false), /^Error: invalid tree JSON/)
})

test('screenUnread says what a tree without the app did not read, and null for a read one', () => {
  const node = { enabled: true, selected: false, hasFocus: false, visible: true, bounds: { x: 0, y: 0, w: 1080, h: 2400 } }
  const statusBarOnly = JSON.stringify({
    rawType: 'android.view.WindowRoot', ...node, unreadableWindows: 0,
    children: [{
      rawType: 'android.widget.FrameLayout', ...node,
      window: { kind: 'system', package: 'com.android.systemui', focused: false },
      children: [],
    }],
  })
  assert.match(screenUnread(statusBarOnly), /only com\.android\.systemui \(system\)/)
  assert.strictEqual(screenUnread(TREE), null)
  assert.throws(() => screenUnread('not json'), /invalid tree JSON/)
})
