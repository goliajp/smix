import { test } from 'node:test'
import assert from 'node:assert'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { dirname, join } from 'node:path'

// __test__ -> smix-node -> crates -> repo root
const repo = dirname(dirname(dirname(dirname(fileURLToPath(import.meta.url)))))
const ciPath = join(repo, '.github', 'workflows', 'ci.yml')
const ci = readFileSync(ciPath, 'utf8')

test('ci.yml builds and uploads the addon for exactly napi.targets', () => {
  const pkg = JSON.parse(readFileSync(join(repo, 'crates', 'smix-node', 'package.json'), 'utf8'))
  const targets = [...pkg.napi.targets].sort()
  assert.ok(targets.length === 3, 'napi.targets is the 3-triple set')

  // The triple set has a single source of truth (napi.targets); what CI
  // builds and what it uploads are each held to it.
  const all = (pattern) => [...ci.matchAll(pattern)].map((m) => m[1]).sort()
  assert.deepEqual(all(/napi build --platform --release --target (\S+)/g), targets)
  assert.deepEqual(all(/^ +name: smix-node-(\S+-\S+)$/gm), targets)
})

test('the prebuild jobs build and package but never publish', () => {
  // The distribution machinery is wired; publish is deferred and user-gated.
  // No publish verb may hide in the workflow.
  for (const verb of ['napi prepublish', 'npm publish', 'cargo publish', 'bun publish']) {
    assert.ok(!ci.includes(verb), `ci.yml must not run ${verb}`)
  }
})
