// Run with: node test/loader-support.mjs
import assert from 'node:assert/strict'
import { pickVersion, supportOf } from '../app/utils/loaderSupport.ts'

const versions = ['26.3', '26.2', '26.1', '1.21.1', '1.8.9']
const support = {
  fabric: { '26.3': true, '26.2': true, '26.1': true, '1.21.1': true },
  neoforge: { '26.3': false, '26.2': true, '26.1': false, '1.21.1': true },
}

assert.equal(supportOf(support, 'vanilla', '1.8.9'), 'yes')
assert.equal(supportOf(support, 'fabric', '1.8.9'), 'no')
assert.equal(supportOf(support, 'neoforge', '26.1'), 'beta')
assert.equal(supportOf(support, 'quilt', '26.3'), 'unknown')

// A supported choice stays, even a beta one.
assert.equal(pickVersion(support, 'neoforge', versions, '26.1'), '26.1')
// An unsupported one moves to the newest stable.
assert.equal(pickVersion(support, 'neoforge', versions, '1.8.9'), '26.2')
assert.equal(pickVersion(support, 'fabric', versions, '1.8.9'), '26.3')
// Going back to a loader that runs the wanted version restores it.
assert.equal(pickVersion(support, 'vanilla', versions, '1.8.9'), '1.8.9')
// Only betas, an unknown loader, nothing at all.
assert.equal(pickVersion({ neoforge: { '26.3': false } }, 'neoforge', versions, '1.8.9'), '26.3')
assert.equal(pickVersion(support, 'quilt', versions, '1.8.9'), '1.8.9')
assert.equal(pickVersion({ forge: {} }, 'forge', versions, '26.3'), '')

console.log('loader support: ok')
