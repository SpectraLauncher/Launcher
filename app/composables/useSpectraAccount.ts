import { invoke } from '@tauri-apps/api/core'

export interface SpectraUser {
  id: string
  name: string | null
  username: string | null
  image: string | null
  email?: string
  emailVerified: boolean
  mcUsername?: string | null
  mcUuid?: string | null
}

export type FriendStatus = 'online' | 'in_game' | 'dnd' | 'offline'
export type PresenceMode = 'visible' | 'dnd' | 'hidden'

export const PRESENCE_MODES: PresenceMode[] = ['visible', 'dnd', 'hidden']

export interface SpectraFriend {
  id: string
  name: string | null
  username: string | null
  image: string | null
  mcUsername?: string | null
  friendshipId: number
  status: FriendStatus
}

export interface FriendRequest {
  id: number
  created: number
  user: Omit<SpectraFriend, 'friendshipId'>
}

const RAIL = 'spectra-signed-in'

export const useSpectraAccount = () => {
  const user = useState<SpectraUser | null>('spectra-user', () => null)
  const loading = useState('spectra-loading', () => false)
  const error = useState<string | null>('spectra-error', () => null)

  const isSignedIn = computed(() => user.value != null)
  // Whether the people rail is there. Until the session is confirmed it goes by
  // the last known answer, so the page does not jump a moment after start.
  const checked = useState('spectra-checked', () => false)
  const remembered = useState('spectra-remembered', () => localStorage.getItem(RAIL) === '1')
  const hasRail = computed(() => isSignedIn.value || (!checked.value && remembered.value))
  // How friends see you; shared so the titlebar avatar and the account panel agree.
  const presence = useState<PresenceMode>('spectra-presence', () => 'visible')

  /** Friends who see that you are playing; null means all of them. */
  const playingFor = useState<string[] | null>('spectra-playing-for', () => null)

  async function api<T>(method: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE', path: string, body?: unknown) {
    return invoke<T>('spectra_api', { method, path, body: body ?? null })
  }

  async function refresh() {
    loading.value = true
    try {
      user.value = await invoke<SpectraUser | null>('spectra_session')
      error.value = null
      checked.value = true
      localStorage.setItem(RAIL, isSignedIn.value ? '1' : '0')
    } catch (e) {
      error.value = errorText(e)
      // Keep the last known account state during a temporary network failure.
      // The native command returns null when the saved session was revoked.
    } finally {
      loading.value = false
    }
  }

  async function setPlayingFor(friends: string[] | null) {
    const saved = await api<{ playingFor?: string[] | null }>('POST', '/api/presence', { playingFor: friends })
    playingFor.value = saved.playingFor ?? null
  }

  /** Shown at once and taken back if the server refuses. */
  async function setPresence(mode: PresenceMode) {
    const before = presence.value
    presence.value = mode
    try {
      await api('POST', '/api/presence', { mode })
    } catch (e) {
      presence.value = before
      throw e
    }
  }

  async function linkMinecraft() {
    const accountId = user.value?.id
    const linked = await invoke<{ uuid: string, username: string } | null>('spectra_link_minecraft').catch(() => null)
    if (!user.value || accountId !== user.value.id) return null
    if (linked) user.value = { ...user.value, mcUuid: linked.uuid, mcUsername: linked.username }
    return linked
  }

  async function login() {
    error.value = null
    const url = await invoke<string>('spectra_login_url')
    await invoke('open_external', { url })
  }

  async function logout() {
    await invoke('spectra_logout').catch(() => {})
    user.value = null
    localStorage.setItem(RAIL, '0')
    useAddonsStore().checkAvailable()
  }

  const displayName = computed(() => user.value?.username || user.value?.name || '')

  return { user, loading, error, isSignedIn, hasRail, presence, displayName, api, refresh, login, logout, linkMinecraft, setPresence, playingFor, setPlayingFor }
}

export function spectraInitial(name?: string | null) {
  const label = (name || '?').trim()
  let hue = 0
  for (const ch of label) hue = (hue * 31 + ch.charCodeAt(0)) % 360
  return { letter: label[0]!.toUpperCase(), hue }
}

export const SPECTRA_STATUS_COLOUR: Record<FriendStatus, string> = {
  online: '#3fb877',
  in_game: '#38bdf8',
  dnd: '#f87171',
  offline: '#6b7079',
}

/** The dot others see for each presence mode you pick. */
export const PRESENCE_STATUS: Record<PresenceMode, FriendStatus> = {
  visible: 'online',
  dnd: 'dnd',
  hidden: 'offline',
}
