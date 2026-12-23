import { test } from 'node:test'
import { execFileSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { dirname, join } from 'node:path'

// apart from ci-config.test.mjs because it needs actionlint, which a hosted runner does not have
const repo = dirname(dirname(dirname(dirname(fileURLToPath(import.meta.url)))))
const ciPath = join(repo, '.github', 'workflows', 'ci.yml')

test('actionlint accepts ci.yml', () => {
  // Throws (non-zero exit) if the workflow is malformed.
  execFileSync('actionlint', [ciPath], { stdio: 'pipe' })
})
