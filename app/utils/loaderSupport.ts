import type { LoaderType } from '~/types/launcher'

/** Per loader: the game versions it runs, and whether it has a stable build there. */
export type LoaderSupport = Partial<Record<LoaderType, Record<string, boolean>>>

/**
 * 'unknown' when the loader's list could not be fetched: it is then offered as
 * usual, because guessing "no" would hide something that works.
 */
export function supportOf(support: LoaderSupport, loader: LoaderType, mc: string): 'yes' | 'beta' | 'no' | 'unknown' {
  if (loader === 'vanilla') return 'yes'
  const games = support[loader]
  if (!games) return 'unknown'
  if (!(mc in games)) return 'no'
  return games[mc] ? 'yes' : 'beta'
}

/** The wanted version when the loader runs it, otherwise the newest one it does, stable first. */
export function pickVersion(support: LoaderSupport, loader: LoaderType, versions: string[], wanted: string): string {
  const runs = versions.filter(v => supportOf(support, loader, v) !== 'no')
  if (runs.includes(wanted)) return wanted
  return runs.find(v => supportOf(support, loader, v) !== 'beta') ?? runs[0] ?? ''
}
