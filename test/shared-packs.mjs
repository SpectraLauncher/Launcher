// Run with: node test/shared-packs.mjs
import assert from 'node:assert/strict'
import { sharedPacks } from '../app/utils/sharedPacks.ts'

const to = (id, extra) => ({ user: { id }, importedRevision: 3, outdated: false, ...extra })
const share = (code, extra) => ({ code, instance_id: null, name: code, revision: 3, role: 'owner', recipients: [], ...extra })
const inst = (id, code, revision) => ({ id, name: id, share_origin: code ? { code, revision, item_ids: [] } : null })

const shares = [
  share('A', { instance_id: 'a', recipients: [to('ola')] }),
  share('B', { recipients: [to('ola', { outdated: true })] }),
  share('C', { recipients: [to('ola', { importedRevision: null, outdated: true, canPush: true })] }),
  share('D', { recipients: [to('ola', { canPush: true })] }),
  share('E', { recipients: [to('tomek')] }),
  share('F', { role: 'collaborator', owner: { id: 'ola' }, recipients: [to('me')] }),
  share('G', { role: 'collaborator', owner: { id: 'ola' }, recipients: [to('me')] }),
  share('H', { role: 'collaborator', owner: { id: 'kuba' }, recipients: [to('me'), to('ola', { outdated: true })] }),
]
const instances = [inst('a'), inst('f', 'F', 2), inst('h', 'H', 3), inst('r', 'R', 1), inst('s', 'S', 4), inst('x', 'X', 1)]
const origins = { R: { owner_id: 'ola', revision: 2 }, S: { owner_id: 'ola', revision: 4 }, X: { owner_id: 'kuba', revision: 9 } }
const invites = [{ code: 'N', name: 'New' }, { code: 'R', name: 'already here' }]

const rows = sharedPacks('ola', shares, instances, origins, invites)
assert.deepEqual(Object.fromEntries(rows.map(r => [r.code, r.state])), {
  A: 'theyLatest', B: 'theyOutdated', C: 'theyMissing', D: 'together',
  F: 'newer', G: 'missing', H: 'theyOutdated', R: 'newer', S: 'latest', N: 'missing',
})
assert.equal(rows.length, 10)
assert.equal(rows.find(r => r.code === 'A').instance.id, 'a')
assert.deepEqual(sharedPacks('nobody', shares, instances, origins), [])

console.log('shared packs: ok')
