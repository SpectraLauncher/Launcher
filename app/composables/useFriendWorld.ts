import { invoke } from '@tauri-apps/api/core'
import { emitTo, listen } from '@tauri-apps/api/event'
import { Window } from '@tauri-apps/api/window'
import type { Instance } from '~/types/launcher'

/** Playing in a friend's world through the two launchers, without a server. */
export const useFriendWorld = () => {
  /** Worlds open to LAN in the running games, and whether friends are let in. */
  const open = useState<Record<string, { sharing: boolean }>>('friend-worlds', () => ({}))
  /** The instance whose world friends are being invited to. */
  const inviting = useState<string | null>('friend-world-inviting', () => null)
  /** The invitation being answered. */
  const invited = useState<string | null>('friend-world-invited', () => null)

  const account = useSpectraAccount()
  const chats = useChats()
  const mc = useMinecraftLaunch()
  const router = useRouter()

  /** In the main window only. */
  async function attach() {
    const stops = await Promise.all([
      listen<{ instance_id: string, open: boolean, sharing: boolean }>('world://changed', ({ payload }) => {
        const { [payload.instance_id]: _, ...others } = open.value
        open.value = payload.open ? { ...others, [payload.instance_id]: { sharing: payload.sharing } } : others
        if (!payload.open && inviting.value === payload.instance_id) inviting.value = null
      }),
      listen<string>('world://join', (e) => { invited.value = e.payload }),
    ])
    const worlds = await invoke<{ instance_id: string, sharing: boolean }[]>('open_worlds')
    open.value = Object.fromEntries(worlds.map(w => [w.instance_id, { sharing: w.sharing }]))
    return () => stops.forEach(stop => stop())
  }

  async function invite(instance: Instance, friendId: string) {
    // A friend without this pack can install it from its code.
    const packs = await account.api<{ shares: PackShare[] }>('GET', '/api/shares').catch(() => null)
    const code = packs?.shares.find(s => s.instance_id === instance.id)?.code ?? instance.share_origin?.code ?? null
    const text = await invoke<string>('invite_to_world', { id: instance.id, code })
    await chats.send({ kind: 'person', id: friendId }, { text })
  }

  const stop = (id: string) => invoke('stop_sharing_world', { id })

  /** Answering opens the main window, wherever the message was read. */
  async function answer(link: string) {
    await emitTo('main', 'world://join', link)
    const main = await Window.getByLabel('main')
    await main?.show()
    await main?.setFocus()
  }

  async function join(id: string, link: string, withoutSandbox: boolean) {
    const port = await invoke<number>('join_world', { id, invite: link, withoutSandbox })
    invited.value = null
    await router.push(`/instance/${id}`)
    // The instance's page shows why the game did not start.
    await mc.launch(id, { kind: 'Multiplayer', host: '127.0.0.1', port }, withoutSandbox).catch(() => {})
  }

  return { open, inviting, invited, attach, invite, stop, answer, join }
}
