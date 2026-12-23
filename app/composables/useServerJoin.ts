import { invoke } from '@tauri-apps/api/core'
import type { Instance } from '~/types/launcher'
import type { ListedServer } from '~/utils/servers'

export const useServerJoin = () => {
  const isOpen = useState('server-join-open', () => false)
  const project = useState<ListedServer | null>('server-join-project', () => null)
  const error = useState<string | null>('server-join-error', () => null)
  const instances = useInstancesStore()
  const mc = useMinecraftLaunch()
  const router = useRouter()

  /** Shows a server and waits; a link from a browser must not start anything by itself. */
  async function show(slug: string) {
    project.value = null
    error.value = null
    isOpen.value = true
    try {
      await instances.ensureLoaded()
      const found = await invoke<ListedServer>('servers_project', { slug })
      if (isOpen.value) project.value = found
    } catch (e) {
      error.value = errorText(e)
    }
  }

  /** Joins straight away when an instance made for this server is still the right one. */
  async function play(server: ListedServer) {
    await instances.ensureLoaded()
    const own = instances.instances.find(i => i.server === server.slug && fitsServer(i, server))
    if (own) return join(own.id, server)
    project.value = server
    error.value = null
    isOpen.value = true
  }

  async function join(instanceId: string, server: ListedServer) {
    isOpen.value = false
    await router.push(`/instance/${instanceId}`)
    try {
      await mc.launch(instanceId, serverQuickPlay(server.server.address))
    } catch {
      return // The instance's page shows why the game did not start.
    }
    invoke('servers_played', { slug: server.slug }).catch(() => {})
  }

  async function createAndJoin(server: ListedServer) {
    const instance = await invoke<Instance>('server_instance', { slug: server.slug })
    await instances.load()
    // Closed while the modpack was downloading: the player went on to do something else.
    if (isOpen.value && project.value?.slug === server.slug) await join(instance.id, server)
  }

  return { isOpen, project, error, show, play, join, createAndJoin }
}
