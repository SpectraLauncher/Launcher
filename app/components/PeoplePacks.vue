<template>
  <div class="min-h-0 flex-1 overflow-y-auto p-5">
    <p v-if="error" role="alert" class="mb-3 text-[13px] text-error">{{ error }}</p>
    <template v-if="sending">
      <div class="mb-3 flex items-center gap-2">
        <h3 class="flex-1 text-[15px] font-semibold text-highlighted">{{ $t('spectra.sendTo', { name: personLabel(person) }) }}</h3>
        <UButton color="neutral" variant="ghost" size="sm" :label="$t('common.cancel')" @click="() => { sending = false }" />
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
      <div class="mb-2 flex items-center gap-2">
        <h3 class="flex-1 text-[15px] font-semibold text-highlighted">{{ $t('spectra.sharedPacks') }}</h3>
        <UButton color="neutral" variant="soft" size="sm" icon="i-lucide-send" :label="$t('spectra.sendPack')" @click="() => { sending = true }" />
      </div>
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
</template>

<script setup lang="ts">
import type { SpectraFriend } from '~/composables/useSpectraAccount'

const props = defineProps<{ person: SpectraFriend }>()

const { t } = useI18n()
const router = useRouter()
const panel = useAccountPanel()
const account = useSpectraAccount()
const notifications = useSpectraNotifications()
const instances = useInstancesStore()
const updatePack = usePackUpdate()
const createWindow = useCreateWindow()
const toast = useToast()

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
  if (await updatePack(p.instance!, p.code)) await load()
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
