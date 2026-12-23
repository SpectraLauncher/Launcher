import type { Instance, QuickPlay } from '~/types/launcher'

export interface ListedServer {
  slug: string
  title: string
  summary: string
  path: string
  icon: string | null
  categories: string[]
  gameVersions: string[]
  follows: number
  server: {
    address: string
    region: string | null
    languages: string[]
    recommended: string | null
    plays: number
    status: { online: boolean, players: number, max: number, version: string } | null
    pack: { versionId: string, number: string, title: string, icon: string | null } | null
  }
}

export const SERVER_REGIONS = ['us_east', 'us_west', 'europe', 'asia', 'australia', 'south_america', 'middle_east', 'russia'] as const

const SERVER_LANGUAGES = 'en es pt fr de it nl ru uk pl cs sk hu ro bg hr sr el tr ar he hi bn ur zh ja ko th vi id ms tl sv no da fi lt lv et af am az be bs ca eo eu fa ga gl hy is ka kk km kn lo mk ml mn mr my ne pa si sl sq sw ta te uz yo zu'.split(' ')

export function languageName(code: string, locale: string): string {
  const name = new Intl.DisplayNames([locale], { type: 'language' }).of(code) ?? code
  return name.charAt(0).toLocaleUpperCase(locale) + name.slice(1)
}

/** English first, then the player's own language, then the rest by name. */
export function languageItems(locale: string) {
  const rank = (code: string) => (code === 'en' ? 0 : code === locale.slice(0, 2) ? 1 : 2)
  return SERVER_LANGUAGES
    .map(value => ({ value, label: languageName(value, locale) }))
    .sort((a, b) => rank(a.value) - rank(b.value) || a.label.localeCompare(b.label, locale))
}

/** An IPv6 address keeps its brackets, which is how the game reads one too. */
export function serverQuickPlay(address: string): QuickPlay & { kind: 'Multiplayer' } {
  const [, host = address, port] = /^(\[[^\]]+\]|[^:]+)(?::(\d+))?$/.exec(address) ?? []
  return { kind: 'Multiplayer', host, port: port ? Number(port) : undefined }
}

/** Whether the server lets this instance in: the same modpack version, or one of its game versions. */
export function fitsServer(instance: Pick<Instance, 'mc_version' | 'modpack_version_id'>, { server, gameVersions }: ListedServer): boolean {
  if (server.pack) return instance.modpack_version_id === server.pack.versionId
  return gameVersions.includes(instance.mc_version)
}
