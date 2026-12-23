<template>
  <div>
    <div class="flex items-center gap-4 rounded-xl bg-muted px-5 py-4">
      <div class="min-w-0 flex-1">
        <p v-if="usage" class="text-2xl font-semibold tabular-nums text-highlighted">{{ fileSize(usage.total) }}</p>
        <span v-else class="block h-8 w-28 animate-pulse rounded bg-elevated" />
        <p class="mt-0.5 text-[13px] text-muted">{{ summary }}</p>
      </div>
      <UButton icon="i-lucide-refresh-cw" color="neutral" variant="soft" size="sm" :loading="loading" :label="$t('settings.refresh')" @click="load" />
    </div>
    <p v-if="error" role="alert" class="mt-3 text-[13px] text-error">{{ error }}</p>

    <SettingsGroup :title="$t('settings.storage.freeUp')" class="!mt-7">
      <SettingsRow v-for="key in CLEANABLE" :id="`storage_${key}`" :key="key">
        <span class="text-[13px] tabular-nums text-muted">{{ usage ? fileSize(bytes(key)) : '' }}</span>
        <UButton color="neutral" variant="soft" size="sm" :label="$t('settings.storage.clean')" :loading="cleaning === key" :disabled="!usage || !bytes(key)" @click="clean(key)" />
      </SettingsRow>
    </SettingsGroup>

    <SettingsGroup v-if="settings" :title="$t('settings.heads.content')">
      <SettingsRow id="share_mod_files" :keys="['share_mod_files']">
        <span v-if="usage?.shared" class="text-[13px] tabular-nums text-muted">{{ $t('settings.storage.shareSaves', { size: fileSize(usage.shared) }) }}</span>
        <USwitch v-model="settings.share_mod_files" :aria-label="$t('settings.storage.share')" />
      </SettingsRow>
    </SettingsGroup>

    <SettingsGroup :title="$t('settings.storage.using')">
      <template v-if="!usage && !error">
        <div v-for="n in 6" :key="n" class="h-14 animate-pulse rounded-xl bg-muted" aria-hidden="true" />
      </template>
      <div v-for="e in usage?.entries ?? []" :key="e.key" class="flex items-center gap-4 rounded-xl bg-muted px-4 py-2.5">
        <div class="min-w-0 flex-1">
          <p class="truncate text-sm font-medium text-highlighted">{{ $t(`settings.storage.entry.${e.key}`) }}</p>
          <div class="mt-1.5 h-1 overflow-hidden rounded-full bg-accented/60"><div class="h-full rounded-full bg-(--ui-text-muted)" :style="{ width: share(e.bytes, top.entries) }" /></div>
        </div>
        <span class="w-20 shrink-0 text-right text-[13px] tabular-nums text-muted">{{ fileSize(e.bytes) }}</span>
        <UButton icon="i-lucide-folder-open" color="neutral" variant="ghost" size="sm" square :aria-label="`${$t('settings.open')}: ${$t(`settings.storage.entry.${e.key}`)}`" :title="$t('settings.open')" @click="run(() => invoke('open_storage_folder', { key: e.key }))" />
      </div>
    </SettingsGroup>

    <SettingsGroup v-if="usage?.instances.length" :title="$t('settings.storage.instances')">
      <template #actions>
        <span class="text-[13px] tabular-nums text-muted">{{ fileSize(instancesTotal) }}</span>
      </template>
      <div v-for="i in usage.instances" :key="i.id" class="flex items-center gap-4 rounded-xl bg-muted px-4 py-2.5">
        <div class="min-w-0 flex-1">
          <p class="truncate text-sm font-medium text-highlighted">{{ i.name }}</p>
          <div class="mt-1.5 h-1 overflow-hidden rounded-full bg-accented/60"><div class="h-full rounded-full bg-(--ui-text-muted)" :style="{ width: share(i.bytes, top.instances) }" /></div>
        </div>
        <span class="w-20 shrink-0 text-right text-[13px] tabular-nums text-muted">{{ fileSize(i.bytes) }}</span>
        <UButton icon="i-lucide-folder-open" color="neutral" variant="ghost" size="sm" square :aria-label="`${$t('settings.open')}: ${i.name}`" :title="$t('settings.open')" @click="run(() => invoke('open_instance_folder', { id: i.id }))" />
      </div>
    </SettingsGroup>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'

interface Usage {
  total: number
  shared: number
  entries: { key: string, bytes: number }[]
  instances: { id: string, name: string, bytes: number }[]
}

const CLEANABLE = ['cache', 'logs'] as const

const { t } = useI18n()
const toast = useToast()
const { settings } = useSettings()

const usage = useState<Usage | null>('storage-usage', () => null)
const loading = ref(false)
const error = ref('')

async function load() {
  loading.value = true
  error.value = ''
  try {
    usage.value = await invoke<Usage>('storage_usage')
  } catch (e) {
    error.value = errorText(e)
  } finally {
    loading.value = false
  }
}
onMounted(load)

const bytes = (key: string) => usage.value?.entries.find(e => e.key === key)?.bytes ?? 0
const instancesTotal = computed(() => usage.value?.instances.reduce((sum, i) => sum + i.bytes, 0) ?? 0)
const top = computed(() => ({
  entries: Math.max(1, ...(usage.value?.entries.map(e => e.bytes) ?? [])),
  instances: Math.max(1, ...(usage.value?.instances.map(i => i.bytes) ?? [])),
}))
const share = (value: number, of: number) => (value ? `${Math.max(1, (value / of) * 100)}%` : '0')

const summary = computed(() => {
  if (!usage.value) return t('settings.storage.measuring')
  const free = CLEANABLE.reduce((sum, key) => sum + bytes(key), 0)
  return free ? t('settings.storage.canFree', { size: fileSize(free) }) : t('settings.storage.nothing')
})

async function run(fn: () => Promise<unknown>) {
  try {
    await fn()
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

const cleaning = ref('')
async function clean(key: string) {
  cleaning.value = key
  await run(async () => {
    const freed = await invoke<number>('clean_storage', { key })
    toast.add({ title: t('settings.storage.freed', { size: fileSize(freed) }), color: 'success' })
  })
  await load()
  cleaning.value = ''
}
</script>
