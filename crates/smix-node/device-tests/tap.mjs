// Run against an already prepared fixture. Its owner supplies the coordinates
// and checks the resulting fixture state independently of the runner's hit chain.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { SmixNodeDriver } from '../index.js'

test('the addon taps the fixture and returns each original hit chain', async () => {
  const port = Number(process.env.SMIX_RUNNER_PORT)
  assert.ok(Number.isInteger(port) && port > 0 && port <= 65535)
  const steps = JSON.parse(process.env.SMIX_TEST_POINTS)
  assert.ok(Array.isArray(steps) && steps.length > 0)
  const bundle = process.env.SMIX_TEST_BUNDLE
  assert.ok(bundle)
  const driver = new SmixNodeDriver(port)
  const session = await driver.openSession(bundle)
  for (const { nx, ny, id } of steps) {
    assert.ok(Number.isFinite(nx) && nx >= 0 && nx <= 1)
    assert.ok(Number.isFinite(ny) && ny >= 0 && ny <= 1)
    assert.ok(typeof id === 'string' && id.length > 0)
    const hit = JSON.parse(await session.tapAtCoord(nx, ny))
    console.log(JSON.stringify({ id, hit }))
    assert.ok(hit.chain.some(entry => entry.identifier === id))
  }
})
