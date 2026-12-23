import type { SpectraFriend, FriendRequest, PresenceMode } from '~/composables/useSpectraAccount'

const FAVOURITES = 'spectra-favourites'
const RANK: Record<string, number> = { in_game: 0, online: 1, dnd: 2, offline: 3 }

export const personLabel = (u: { username: string | null, name: string | null } | null) =>
  u?.username || u?.name || '—'

export const useFriends = () => {
  const account = useSpectraAccount()
  const friends = useState<SpectraFriend[]>('spectra-friends', () => [])
  const incoming = useState<FriendRequest[]>('spectra-incoming', () => [])
  const outgoing = useState<FriendRequest[]>('spectra-outgoing', () => [])
  const loaded = useState('spectra-friends-loaded', () => false)
  const error = useState('spectra-friends-error', () => '')
  const favourites = useState<string[]>('spectra-favourites', () => {
    try {
      return JSON.parse(localStorage.getItem(FAVOURITES) ?? '[]')
    } catch {
      return []
    }
  })

  const isFavourite = (id: string) => favourites.value.includes(id)
  const starred = computed(() => friends.value.filter(f => isFavourite(f.id)))
  const others = computed(() => friends.value.filter(f => !isFavourite(f.id)))

  function toggleFavourite(id: string) {
    favourites.value = isFavourite(id) ? favourites.value.filter(f => f !== id) : [...favourites.value, id]
    localStorage.setItem(FAVOURITES, JSON.stringify(favourites.value))
  }

  async function load() {
    if (!account.isSignedIn.value) return
    try {
      const res = await account.api<{
        friends: SpectraFriend[]
        incoming: FriendRequest[]
        outgoing: FriendRequest[]
        presence: PresenceMode
        playingFor?: string[] | null
      }>('GET', '/api/friends')
      friends.value = [...res.friends].sort((x, y) =>
        (RANK[x.status] ?? 9) - (RANK[y.status] ?? 9) || personLabel(x).localeCompare(personLabel(y)))
      incoming.value = res.incoming
      outgoing.value = res.outgoing
      account.presence.value = res.presence ?? 'visible'
      account.playingFor.value = res.playingFor ?? null
      error.value = ''
    } catch (e) {
      error.value = errorText(e)
    } finally {
      loaded.value = true
    }
  }

  function clear() {
    friends.value = []
    incoming.value = []
    outgoing.value = []
    loaded.value = false
    error.value = ''
  }

  return { friends, incoming, outgoing, loaded, error, starred, others, isFavourite, toggleFavourite, load, clear }
}
