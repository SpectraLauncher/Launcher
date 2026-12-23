<template>
  <div class="flex h-full">
    <aside class="flex w-60 shrink-0 flex-col border-r border-default">
      <nav class="min-h-0 flex-1 overflow-y-auto px-3 pt-6 pb-4" :aria-label="$t('settings.title')">
        <div v-for="g in groups" :key="g.key" class="mt-5 first:mt-0">
          <p :id="`settings-group-${g.key}`" class="px-3 pb-1.5 text-[13px] font-medium text-dimmed">{{ $t(`settings.groups.${g.key}`) }}</p>
          <ul :aria-labelledby="`settings-group-${g.key}`" class="space-y-0.5">
            <li v-for="item in g.sections" :key="item.key">
              <button
                type="button"
                class="flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left text-sm font-medium transition-colors"
                :class="section === item.key && !query ? 'bg-elevated text-highlighted' : 'text-toned hover:bg-elevated/60 hover:text-highlighted'"
                :aria-current="section === item.key && !query ? 'page' : undefined"
                @click="go(item.key)"
              >
                <UIcon :name="item.icon" class="size-4.5 shrink-0" />
                <span class="min-w-0 truncate">{{ $t(`settings.sections.${item.key}`) }}</span>
              </button>
            </li>
          </ul>
        </div>
      </nav>

      <div class="shrink-0 space-y-1 border-t border-default px-6 py-4 text-[13px] text-muted">
        <p class="font-medium tabular-nums text-toned">Spectra Launcher {{ version }}</p>
        <p v-if="system?.os" class="truncate [@media(max-height:760px)]:hidden" :title="system.os">{{ system.os }}</p>
        <p v-if="system?.cpu" class="truncate [@media(max-height:760px)]:hidden" :title="system.cpu">{{ system.cpu }}</p>
        <p v-if="system?.memory_mb" class="tabular-nums [@media(max-height:760px)]:hidden">RAM {{ Math.round(system.memory_mb / 1024) }} GB</p>
        <p class="[@media(max-height:760px)]:hidden">{{ $t('settings.madeBy') }} <a href="https://github.com/MakotoPD" target="_blank" rel="noopener noreferrer" class="text-toned hover:text-highlighted">MakotoPD</a></p>
        <UButton
          v-if="updater.available.value"
          color="primary"
          size="sm"
          icon="i-lucide-download"
          class="!mt-2"
          :loading="updater.status.value === 'downloading' || updater.status.value === 'ready'"
          :label="updateLabel"
          @click="updater.downloadAndInstall()"
        />
        <UButton
          v-else
          color="neutral"
          variant="soft"
          size="sm"
          icon="i-lucide-refresh-cw"
          class="!mt-2"
          :loading="updater.status.value === 'checking'"
          :label="updater.status.value === 'uptodate' ? $t('update.uptodate') : $t('update.check')"
          @click="() => { updater.checkForUpdates(false) }"
        />
      </div>
    </aside>

    <div class="flex min-w-0 flex-1 flex-col">
      <header class="mx-auto flex w-full max-w-[1060px] shrink-0 flex-wrap items-center gap-4 px-8 pt-7 pb-5">
        <h1 class="min-w-0 flex-1 truncate text-[22px] font-semibold tracking-[-0.01em] text-highlighted">
          {{ query.trim() ? $t('settings.results') : $t(`settings.sections.${section}`) }}
        </h1>
        <AddonSlot name="settings.header" />
        <UInput v-model="query" icon="i-lucide-search" class="w-64" :placeholder="$t('settings.search')" :aria-label="$t('settings.search')" @keydown.esc="query = ''" />
      </header>

      <div ref="scroller" class="min-h-0 flex-1 overflow-y-auto">
        <div class="mx-auto w-full max-w-[1060px] px-8 pb-10">
          <p v-if="error" role="alert" class="mb-4 text-[13px] text-error">{{ error }}</p>

          <template v-if="query.trim()">
            <p v-if="!results.length" class="text-sm text-muted">{{ $t('settings.noResults') }}</p>
            <SettingsGroup v-for="r in results" :key="r.section" :title="$t(`settings.sections.${r.section}`)">
              <button
                v-for="item in r.items"
                :key="item.id"
                type="button"
                class="flex w-full items-center gap-4 rounded-xl bg-muted px-4 py-3 text-left transition-colors hover:bg-elevated"
                @click="go(r.section, item.id)"
              >
                <UIcon :name="item.icon" class="size-5 shrink-0 text-muted" />
                <span class="min-w-0 flex-1">
                  <span class="block text-sm font-medium text-highlighted">{{ item.title }}</span>
                  <span v-if="item.desc" class="block truncate text-[13px] text-muted">{{ item.desc }}</span>
                </span>
                <UIcon name="i-lucide-chevron-right" class="size-4 shrink-0 text-dimmed" />
              </button>
            </SettingsGroup>
          </template>

          <template v-else>
            <SettingsLauncher v-if="section === 'launcher'" />
            <SettingsJava v-else-if="section === 'java'" />
            <SettingsStorage v-else-if="section === 'storage'" />
            <SettingsAppearance v-else-if="section === 'appearance'" />
            <SettingsLanguage v-else-if="section === 'language'" />
            <AddonSettings v-else-if="section === 'addons'" :dev-mode="settings?.addon_dev_mode ?? false" />
            <SettingsMinecraft v-else-if="section === 'minecraft'" />
            <SettingsAccounts v-else-if="section === 'accounts'" />
            <SyncSettings v-else-if="section === 'sync'" />
            <SettingsDeveloper v-else-if="section === 'developer'" />
            <SettingsChangelog v-else-if="section === 'changelog'" :version="version" />
          </template>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { getVersion } from '@tauri-apps/api/app'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const updater = useAutoUpdate()
const addons = useAddonsStore()
const { settings, error, load, saveSoon, flush } = useSettings()

const groups = computed(() => SETTINGS_GROUPS.map(g => ({
  ...g,
  sections: g.sections.filter(item => item.key !== 'addons' || addons.available),
})))
const shown = computed(() => groups.value.flatMap(g => g.sections.map(item => item.key)))

// The open section lives in the URL, so other screens can link straight to e.g. Java or Accounts.
const section = computed<SettingsSection>(() => {
  const asked = String(route.query.section ?? '')
  const key = OLD_SECTIONS[asked] ?? asked
  return shown.value.find(k => k === key) ?? 'launcher'
})

const query = ref('')
const found = useState<string>('settings-found', () => '')
const scroller = ref<HTMLElement | null>(null)
let fade: ReturnType<typeof setTimeout> | undefined

async function go(to: SettingsSection, id?: string) {
  query.value = ''
  await router.replace({ query: { ...route.query, section: to === 'launcher' ? undefined : to } })
  await nextTick()
  if (!id) return scroller.value?.scrollTo(0, 0)
  document.getElementById(`setting-${id}`)?.scrollIntoView({ block: 'center' })
  found.value = id
  clearTimeout(fade)
  fade = setTimeout(() => { found.value = '' }, 1500)
}

const results = computed(() => {
  const words = query.value.trim().toLowerCase().split(/\s+/).filter(Boolean)
  const all = Object.entries(SETTINGS as Record<string, { section: SettingsSection, icon: string, title: string, desc?: string }>)
    .map(([id, s]) => ({ id, section: s.section, icon: s.icon, title: t(s.title), desc: s.desc ? t(s.desc) : '' }))
    .filter((s) => {
      const text = `${s.title} ${s.desc} ${t(`settings.sections.${s.section}`)}`.toLowerCase()
      return shown.value.includes(s.section) && words.every(w => text.includes(w))
    })
  return shown.value
    .map(key => ({ section: key, items: all.filter(s => s.section === key) }))
    .filter(r => r.items.length)
})

const updateLabel = computed(() => updater.status.value === 'ready'
  ? t('update.ready')
  : updater.status.value === 'downloading'
    ? t('update.downloading', { progress: updater.progress.value })
    : t('update.available', { version: updater.newVersion.value }))

const version = ref('')
const system = useState<{ os: string | null, cpu: string | null, memory_mb: number } | null>('system-info', () => null)

// Loading fills the settings too, and that is nothing to save.
let ready = false
watch(settings, () => { if (ready) saveSoon() }, { deep: true })
onMounted(async () => {
  getVersion().then((v) => { version.value = v })
  if (!system.value) invoke<typeof system.value>('get_system_info').then((info) => { system.value = info }).catch(() => {})
  await load()
  await nextTick()
  ready = true
})
onBeforeUnmount(() => {
  clearTimeout(fade)
  flush()
})
</script>
