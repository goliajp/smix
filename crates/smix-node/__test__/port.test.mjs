import { test } from 'node:test'
import assert from 'node:assert'
import { SmixNodeDriver } from '../index.js'

test('a port past 65535 is refused, not wrapped to another port', () => {
  assert.throws(() => new SmixNodeDriver(65536), /65536/)
})

test('a port in range constructs', () => {
  assert.ok(new SmixNodeDriver(22087))
})
