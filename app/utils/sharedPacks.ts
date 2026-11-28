import type { Instance } from '~/types/launcher'

export interface PackShare {
  code: string
  instance_id: string | null
  name: string | null
  revision: number
  role?: 'owner' | 'collaborator'
  owner?: { id: string }
  recipients: { user: { id: string }, importedRevision: number | null, outdated: boolean, canPush?: boolean }[]
}

/** A pack someone else owns, looked up by the code an instance was made from. */
export type PackOrigins = Record<string, { owner_id: string | null, revision: number } | null>

export interface SharedPack {
  code: string
  name: string
  instance: Instance | null
  state: 'together' | 'theyLatest' | 'theyOutdated' | 'theyMissing' | 'latest' | 'newer' | 'missing'
}

function theirState(r: PackShare['recipients'][number]): SharedPack['state'] {
  if (r.importedRevision == null) return 'theyMissing'
  if (r.outdated) return 'theyOutdated'
  return r.canPush ? 'together' : 'theyLatest'
}

type LocalInstance = Pick<Instance, 'id' | 'name' | 'share_origin'>

/** Every pack you and a friend both have a part in, and who is behind. */
export function sharedPacks(
  friendId: string,
  shares: PackShare[],
  instances: Instance[],
  origins: PackOrigins,
  invites: { code: string, name: string }[] = [],
): SharedPack[] {
  const local = (code: string) => instances.find((i: LocalInstance) => i.share_origin?.code === code) ?? null
  const rows: SharedPack[] = []

  for (const s of shares) {
    const friend = s.recipients.find(r => r.user.id === friendId)
    if (s.role !== 'collaborator') {
      if (!friend) continue
      rows.push({
        code: s.code,
        name: s.name ?? s.code,
        instance: instances.find(i => i.id === s.instance_id) ?? null,
        state: theirState(friend),
      })
    } else if (friend || s.owner?.id === friendId) {
      const mine = local(s.code)
      rows.push({
        code: s.code,
        name: s.name ?? s.code,
        instance: mine,
        state: !mine ? 'missing'
          : mine.share_origin!.revision < s.revision ? 'newer'
            : friend ? theirState(friend) : 'together',
      })
    }
  }

  for (const i of instances) {
    const code = i.share_origin?.code
    const origin = code ? origins[code] : null
    if (!code || origin?.owner_id !== friendId || rows.some(r => r.code === code)) continue
    rows.push({ code, name: i.name, instance: i, state: i.share_origin!.revision < origin.revision ? 'newer' : 'latest' })
  }

  for (const { code, name } of invites) {
    if (!rows.some(r => r.code === code) && !local(code)) rows.push({ code, name, instance: null, state: 'missing' })
  }

  return rows
}
