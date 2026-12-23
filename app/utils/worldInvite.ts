/** What an invitation to a friend's world says; the way in stays between the two launchers. */
export interface WorldInvite { name: string, mc: string, loader: string, code: string | null }

const LINK = 'spectra://world/'

export const isWorldInvite = (text: string | null | undefined): text is string => !!text?.startsWith(LINK)

export function readWorldInvite(text: string): WorldInvite | null {
  try {
    const bytes = Uint8Array.from(atob(text.trim().slice(LINK.length).replace(/-/g, '+').replace(/_/g, '/')), c => c.charCodeAt(0))
    const { name, mc, loader, code } = JSON.parse(new TextDecoder().decode(bytes))
    if (![name, mc, loader].every(v => typeof v === 'string')) return null
    return { name, mc, loader, code: typeof code === 'string' ? code : null }
  } catch {
    return null
  }
}

/** The instances that can join: the same pack first, then the same version and loader. */
export function fitsWorld<T extends { mc_version: string, loader: { type: string }, share_origin?: { code: string } | null }>(instances: T[], invite: WorldInvite): T[] {
  const pack = instances.filter(i => invite.code && i.share_origin?.code === invite.code)
  return [...pack, ...instances.filter(i => !pack.includes(i) && i.mc_version === invite.mc && i.loader.type === invite.loader)]
}
