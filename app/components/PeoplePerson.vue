<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <header class="shrink-0 border-b border-default px-6 pt-6 pb-5">
      <div class="flex items-center gap-4">
        <PersonAvatar :person="person" :size="64" :status="person.status" />
        <div class="min-w-0 flex-1">
          <h2 class="truncate text-lg font-semibold text-highlighted">{{ personLabel(person) }}</h2>
          <p class="truncate text-[13px] text-muted">{{ statusText }}</p>
          <p v-if="person.mcUsername && person.status !== 'in_game'" class="truncate text-[13px] text-muted">{{ person.mcUsername }}</p>
        </div>
        <UButton
          icon="i-lucide-x"
          color="neutral"
          variant="ghost"
          size="sm"
          square
          class="self-start"
          :aria-label="$t('common.close')"
          :title="$t('common.close')"
          @click="panel.close()"
        />
      </div>

      <div v-if="removing" class="mt-5" role="alertdialog" aria-labelledby="remove-question" @keydown.esc.stop="removing = false">
        <p id="remove-question" class="text-sm wrap-anywhere text-toned">{{ $t('spectra.removeConfirm', { name: personLabel(person) }) }}</p>
        <div class="mt-3 flex flex-wrap gap-2">
          <UButton ref="keep" color="neutral" variant="soft" :label="$t('common.cancel')" @click="removing = false" />
          <UButton color="error" :label="$t('spectra.removeFriend')" :loading="busy === 'remove'" @click="remove" />
        </div>
      </div>
      <div v-else class="mt-5 flex items-center gap-2">
        <UButton
          color="neutral"
          variant="soft"
          icon="i-lucide-send"
          :label="$t('spectra.sendPack')"
          :aria-expanded="sending"
          class="min-w-0"
          :class="{ 'bg-accented text-highlighted': sending }"
          @click="sending = !sending"
        />
        <UButton v-if="person.username" color="neutral" variant="soft" trailing-icon="i-lucide-arrow-up-right" class="shrink-0" :label="$t('spectra.profile')" @click="openProfile" />
        <UButton
          color="neutral"
          variant="soft"
          square
          class="ml-auto shrink-0"
          :aria-label="favourite ? $t('spectra.unfavourite') : $t('spectra.favourite')"
          :title="favourite ? $t('spectra.unfavourite') : $t('spectra.favourite')"
          :aria-pressed="favourite"
          @click="friends.toggleFavourite(person.id)"
        >
          <svg viewBox="0 0 24 24" class="size-5" :class="{ 'text-primary': favourite }" :fill="favourite ? 'currentColor' : 'none'" stroke="currentColor" stroke-width="2" stroke-linejoin="round" aria-hidden="true"><path d="M12 2.5l2.95 5.98 6.6.96-4.78 4.65 1.13 6.57L12 17.56l-5.9 3.1 1.13-6.57L2.45 9.44l6.6-.96z" /></svg>
        </UButton>
        <UDropdownMenu :items="menu" :content="{ align: 'end' }">
          <UButton color="neutral" variant="soft" square class="shrink-0" icon="i-lucide-ellipsis" :aria-label="$t('spectra.more')" :title="$t('spectra.more')" />
        </UDropdownMenu>
      </div>
      <p v-if="error" role="alert" class="mt-3 text-[13px] text-error">{{ error }}</p>
    </header>

    <div class="min-h-0 flex-1 overflow-y-auto px-6 py-5">
      <template v-if="sending">
        <div class="mb-3 flex items-center gap-2">
          <h3 class="flex-1 text-[15px] font-semibold text-highlighted">{{ $t('spectra.sendTo', { name: personLabel(person) }) }}</h3>
          <UButton color="neutral" variant="ghost" size="sm" :label="$t('common.cancel')" @click="sending = false" />
        </div>
        <p v-if="loadError" role="alert" class="flex flex-col items-start gap-3 text-[13px] text-error">
          {{ loadError }}
          <UButton size="sm" color="neutral" variant="soft" icon="i-lucide-refresh-cw" :label="$t('common.retry')" @click="load" />
        </p>
        <div v-else-if="loading" aria-hidden="true">
          <div v-for="n in 3" :key="n" class="flex items-center gap-3 py-2">
            <span class="size-10 shrink-0 animate-pulse rounded-lg bg-elevated" />
            <span class="h-3.5 w-2/5 animate-pulse rounded bg-elevated" />
          </div>
        </div>
        <ul v-else-if="sendable.length" class="-mx-2">
          <li v-for="s in sendable" :key="s.code" class="flex items-center gap-3 rounded-lg px-2 py-2">
            <InstanceIcon v-if="instanceOf(s)" :instance="instanceOf(s)!" class="size-10 rounded-lg" />
            <span v-else class="size-10 shrink-0 rounded-lg bg-accented" />
            <span class="min-w-0 flex-1 truncate font-medium text-highlighted">{{ packName(s) }}</span>
            <UButton size="sm" color="neutral" variant="soft" :label="$t('spectra.send')" :aria-label="`${$t('spectra.send')}: ${packName(s)}`" :loading="busy === s.code" @click="send(s.code)" />
          </li>
        </ul>
        <p v-else class="text-[13px] text-muted">{{ $t('spectra.nothingToSend') }}</p>

        <template v-if="!loading && !loadError && unshared.length">
          <h4 class="mt-6 text-[13px] font-medium text-toned">{{ $t('spectra.notSharedYet') }}</h4>
          <p class="mt-0.5 mb-2 text-[13px] text-muted">{{ $t('spectra.notSharedHint') }}</p>
          <ul class="-mx-2">
            <li v-for="i in unshared" :key="i.id">
              <button type="button" class="flex w-full items-center gap-3 rounded-lg px-2 py-2 text-left transition-colors hover:bg-elevated" @click="openShare(i.id)">
                <InstanceIcon :instance="i" class="size-10 rounded-lg" />
                <span class="min-w-0 flex-1 truncate font-medium text-default">{{ i.name }}</span>
                <UIcon name="i-lucide-chevron-right" class="size-4 shrink-0 text-dimmed" />
              </button>
            </li>
          </ul>
        </template>
      </template>

      <template v-else>
        <h3 class="mb-2 text-[15px] font-semibold text-highlighted">{{ $t('spectra.sharedPacks') }}</h3>
        <div v-if="loading" aria-hidden="true">
          <div v-for="n in 3" :key="n" class="flex items-center gap-3 border-t border-default py-3 first:border-t-0">
            <span class="size-10 shrink-0 animate-pulse rounded-lg bg-elevated" />
            <span class="flex-1 space-y-2">
              <span class="block h-3.5 w-2/5 animate-pulse rounded bg-elevated" />
              <span class="block h-3 w-3/5 animate-pulse rounded bg-elevated" />
            </span>
          </div>
        </div>
        <p v-else-if="loadError" role="alert" class="flex flex-col items-start gap-3 text-[13px] text-error">
          {{ loadError }}
          <UButton size="sm" color="neutral" variant="soft" icon="i-lucide-refresh-cw" :label="$t('common.retry')" @click="load" />
        </p>
        <p v-else-if="!packs.length" class="text-[13px] text-muted">{{ $t('spectra.noSharedPacks', { name: personLabel(person) }) }}</p>
        <ul v-else>
          <li v-for="p in packs" :key="p.code" class="flex items-center gap-3 border-t border-default py-2.5 first:border-t-0">
            <component
              :is="p.instance ? 'button' : 'div'"
              :type="p.instance ? 'button' : undefined"
              class="group flex min-w-0 flex-1 items-center gap-3 rounded-lg text-left"
              @click="p.instance && openInstance(p.instance.id)"
            >
              <InstanceIcon v-if="p.instance" :instance="p.instance" class="size-10 rounded-lg" />
              <span v-else class="flex size-10 shrink-0 items-center justify-center rounded-lg bg-accented font-semibold text-highlighted">{{ instanceInitial({ name: p.name }) }}</span>
              <span class="min-w-0 flex-1">
                <span class="block truncate font-medium text-highlighted" :class="{ 'group-hover:underline': p.instance }">{{ p.instance?.name ?? p.name }}</span>
                <span class="block text-[13px] text-muted">{{ $t(`spectra.pack.${p.state}`, { name: personLabel(person) }) }}</span>
              </span>
            </component>
            <UButton v-if="p.state === 'newer' && p.instance" size="sm" color="neutral" variant="soft" :label="$t('spectra.update')" :loading="busy === p.code" @click="update(p)" />
            <UButton v-else-if="p.state === 'missing'" size="sm" color="neutral" variant="soft" :label="$t('spectra.install')" @click="install(p.code)" />
          </li>
        </ul>
      </template>
    </div>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import type { SpectraFriend } from '~/composables/useSpectraAccount'

const props = defineProps<{ person: SpectraFriend }>()

const { t } = useI18n()
const router = useRouter()
const panel = useAccountPanel()
const account = useSpectraAccount()
const friends = useFriends()
const notifications = useSpectraNotifications()
const instances = useInstancesStore()
const updatePack = usePackUpdate()
const createWindow = useCreateWindow()
const toast = useToast()

const favourite = computed(() => friends.isFavourite(props.person.id))
const statusText = computed(() => {
  const { status, mcUsername } = props.person
  return status === 'in_game' && mcUsername ? t('spectra.playingAs', { name: mcUsername }) : t(`spectra.status.${status}`)
})

const menu = computed(() => [[
  { label: t('spectra.removeFriend'), icon: 'i-lucide-user-minus', onSelect: () => { removing.value = true } },
]])

const busy = ref('')
const error = ref('')
async function run(key: string, fn: () => Promise<unknown>) {
  busy.value = key
  error.value = ''
  try {
    await fn()
  } catch (e) {
    error.value = errorText(e)
  } finally {
    busy.value = ''
  }
}

const removing = ref(false)
const keep = ref<{ $el: HTMLElement } | null>(null)
// After the menu that asked has handed the focus back.
watch(removing, (on) => { if (on) setTimeout(() => keep.value?.$el.focus(), 50) })
const remove = () => run('remove', async () => {
  await account.api('DELETE', `/api/friends/${props.person.friendshipId}`)
  await friends.load()
})

const openProfile = () => run('profile', async () => {
  await openExternal(await invoke<string>('spectra_profile_url', { username: props.person.username }))
})

// --- packs ---------------------------------------------------------------------
const shares = ref<PackShare[]>([])
const origins = useState<PackOrigins>('pack-origins', () => ({}))
const loading = ref(true)
const loadError = ref('')

const invites = computed(() => notifications.items.value
  .filter(n => n.actor?.id === props.person.id && n.shareCode && (n.kind === 'instance_invite' || n.kind === 'instance_collab'))
  .map(n => ({ code: n.shareCode!, name: n.data?.name ?? n.shareCode! })))
const packs = computed(() => sharedPacks(props.person.id, shares.value, instances.instances, origins.value, invites.value))

async function load() {
  loadError.value = ''
  loading.value = !shares.value.length
  try {
    shares.value = (await account.api<{ shares: PackShare[] }>('GET', '/api/shares')).shares
    // Packs you only received are not in that list; their code says who made them.
    const own = new Set(shares.value.map(s => s.code))
    const codes = [...new Set(instances.instances.map(i => i.share_origin?.code).filter((c): c is string => !!c && !own.has(c)))]
    const found = await Promise.all(codes.map(async c =>
      [c, await account.api<PackOrigins[string]>('GET', `/api/share/${c}?meta`).catch(() => null)] as const))
    origins.value = Object.fromEntries(found)
  } catch (e) {
    loadError.value = errorText(e)
  } finally {
    loading.value = false
  }
}
onMounted(load)

function openInstance(id: string) {
  panel.close()
  router.push(`/instance/${id}`)
}

function install(code: string) {
  panel.close()
  createWindow.openWithCode(code)
}

const update = (p: SharedPack) => run(p.code, async () => {
  await updatePack(p.instance!, p.code)
  await load()
})

// --- sending -------------------------------------------------------------------
const sending = ref(false)
const instanceOf = (s: PackShare) =>
  instances.instances.find(i => i.id === s.instance_id || i.share_origin?.code === s.code) ?? null
const packName = (s: PackShare) => instanceOf(s)?.name ?? s.name ?? s.code
const sendable = computed(() => shares.value.filter(s =>
  s.owner?.id !== props.person.id && !s.recipients.some(r => r.user.id === props.person.id)))
const unshared = computed(() => instances.instances.filter(i =>
  !shares.value.some(s => s.instance_id === i.id || s.code === i.share_origin?.code)))

const send = (code: string) => run(code, async () => {
  const { sent } = await account.api<{ sent: number }>('POST', `/api/share/${code}/invite`, { userIds: [props.person.id], canPush: false })
  if (!sent) throw new Error(t('spectra.notSent'))
  toast.add({ title: t('spectra.packSent', { name: personLabel(props.person) }), color: 'success' })
  sending.value = false
  await load()
})

function openShare(id: string) {
  panel.close()
  router.push(`/instance/${id}?tab=share`)
}
</script>
