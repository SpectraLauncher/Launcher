<template>
  <div class="flex h-full flex-col border-t border-default bg-default">
    <div v-if="error" class="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center">
      <p class="max-w-md text-sm text-error">{{ error }}</p>
      <UButton color="neutral" variant="soft" :label="$t('common.retry')" @click="load" />
    </div>

    <div v-else class="flex min-h-0 flex-1">
      <section class="flex min-w-0 flex-1 flex-col" :aria-label="$t('instance.tabs.mods')">
        <div class="flex shrink-0 items-center gap-3 px-5 py-3">
          <div class="min-w-0 flex-1">
            <h1 class="truncate text-base font-semibold text-highlighted">{{ instance?.name }}</h1>
            <p class="text-xs text-muted">{{ $t('serverPack.hint') }}</p>
          </div>
          <UInput v-model="search" icon="i-lucide-search" variant="soft" :placeholder="$t('mods.searchPlaceholder')" class="w-56" />
        </div>

        <div v-if="loading" class="flex flex-1 items-center justify-center gap-2 text-sm text-muted">
          <UIcon name="i-lucide-loader-circle" class="size-4 animate-spin" />
          {{ $t('serverPack.checking') }}
        </div>
        <div v-else class="min-h-0 flex-1 space-y-5 overflow-y-auto px-5 pb-5">
          <p v-if="!mods.length" class="py-16 text-center text-sm text-muted">{{ $t('serverPack.noMods') }}</p>
          <p v-else-if="!groups.length" class="py-16 text-center text-sm text-muted">{{ $t('modrinth.noResults') }}</p>
          <div v-for="group in groups" :key="group.key">
            <div class="sticky top-0 z-10 flex items-center gap-3 bg-default py-2">
              <UCheckbox
                :model-value="group.on === group.mods.length ? true : group.on ? 'indeterminate' : false"
                :aria-label="$t(`serverPack.groups.${group.key}`)"
                @update:model-value="pick(group.mods, group.on !== group.mods.length)"
              />
              <h2 class="text-sm font-semibold text-highlighted">{{ $t(`serverPack.groups.${group.key}`) }}</h2>
              <span class="text-xs tabular-nums text-dimmed">{{ group.on }} / {{ group.mods.length }}</span>
              <span class="truncate text-xs text-muted">{{ $t(`serverPack.groupHints.${group.key}`) }}</span>
            </div>
            <ul class="overflow-hidden rounded-xl border" :class="group.key === 'check' ? 'border-amber-500/40' : 'border-default'">
              <li v-for="m in group.mods" :key="m.filename" class="flex items-center gap-3 border-b border-default/50 px-3 last:border-0 hover:bg-muted">
                <UCheckbox :id="`mod-${m.filename}`" :model-value="picked.has(m.filename)" @update:model-value="pick([m], !picked.has(m.filename))" />
                <label :for="`mod-${m.filename}`" class="flex min-w-0 flex-1 cursor-pointer items-center gap-3 py-2" :class="{ 'opacity-60': !picked.has(m.filename) }">
                  <img v-if="contentIconUrl(m)" :src="contentIconUrl(m)" loading="lazy" class="size-8 rounded-md object-cover" alt="" />
                  <span v-else class="flex size-8 shrink-0 items-center justify-center rounded-md bg-elevated"><UIcon name="i-lucide-puzzle" class="size-4 text-neutral-500" /></span>
                  <span class="min-w-0 flex-1">
                    <span class="block truncate text-sm font-medium" :title="m.filename">{{ m.name ?? m.filename }}</span>
                    <span class="block truncate text-xs text-muted">{{ reason(m) }}</span>
                  </span>
                </label>
              </li>
            </ul>
          </div>
        </div>
      </section>

      <aside class="flex w-80 shrink-0 flex-col border-l border-default">
        <h2 class="shrink-0 px-4 pt-4 pb-2 text-sm font-semibold text-highlighted">{{ $t('serverPack.files') }}</h2>
        <div class="min-h-0 flex-1 overflow-y-auto px-2">
          <FileTree v-if="ready" :key="id" :instance-id="id" :hide="['mods']" :excluded="excluded" :included="included" :toggle="toggle" />
        </div>
        <div v-if="hasLoader" class="shrink-0 border-t border-default p-4">
          <USwitch v-model="startFiles" :label="$t('serverPack.startFiles')" :description="$t('serverPack.startFilesHint')" />
        </div>
      </aside>
    </div>

    <div class="flex shrink-0 items-center justify-between gap-3 border-t border-default px-5 py-3">
      <p class="text-sm text-muted">{{ ready ? $t('serverPack.count', { n: picked.size, all: mods.length }) : '' }}</p>
      <UButton icon="i-lucide-package" :label="$t('export.exportBtn')" :loading="exporting" :disabled="!ready" @click="exportPack" />
    </div>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import { save } from '@tauri-apps/plugin-dialog'
import type { Instance, ModEntry } from '~/types/launcher'

definePageMeta({ layout: 'browser' })

/** Files of the player, and of mods that only run in the client. */
const CLIENT_FILES = [
  'resourcepacks', 'shaderpacks', 'schematics', 'options.txt', 'optionsof.txt', 'optionsshaders.txt', 'servers.dat', 'servers.dat_old',
  'usercache.json', 'usernamecache.json', 'realms_persistence.json', 'command_history.txt', 'hotbar.nbt', 'downloads', 'debug',
  'replay_recordings', 'replay_videos', '.replay_cache', '.bobby', 'xaero', 'XaeroWaypoints', 'XaeroWorldMap', 'journeymap', 'Distant_Horizons_server_data',
]

interface ServerMod { filename: string, keep: boolean, needed_by: string | null }
type Row = ModEntry & ServerMod
interface Saved { mods: Record<string, boolean>, excluded: string[], included: string[], startFiles: boolean }

const { t } = useI18n()
const toast = useToast()
const route = useRoute()

const id = ref(String(route.query.id ?? ''))
const instance = ref<Instance | null>(null)
const mods = ref<Row[]>([])
const picked = ref(new Set<string>())
const { excluded, included, toggle } = useFileTicks()
const startFiles = ref(true)
const search = ref('')
const loading = ref(false)
const ready = ref(false)
const exporting = ref(false)
const error = ref<string | null>(null)

const hasLoader = computed(() => !!instance.value && instance.value.loader.type !== 'vanilla')

const GROUPS = ['check', 'server', 'client'] as const
const groupOf = (m: Row): typeof GROUPS[number] => {
  if (!m.keep) return 'client'
  return !m.env || (m.env === 'client' && m.env_from === 'guess') ? 'check' : 'server'
}
const groups = computed(() => {
  const q = search.value.trim().toLowerCase()
  const shown = mods.value.filter(m => !q || (m.name ?? '').toLowerCase().includes(q) || m.filename.toLowerCase().includes(q))
  return GROUPS.map((key) => {
    const inside = shown.filter(m => groupOf(m) === key)
    return { key, mods: inside, on: inside.filter(m => picked.value.has(m.filename)).length }
  }).filter(group => group.mods.length)
})

function pick(which: Row[], on: boolean) {
  const next = new Set(picked.value)
  for (const m of which) on ? next.add(m.filename) : next.delete(m.filename)
  picked.value = next
}

function reason(m: Row) {
  if (m.needed_by) {
    const by = mods.value.find(other => other.filename === m.needed_by)
    return t('serverPack.neededBy', { name: by?.name ?? m.needed_by })
  }
  if (!m.env || !m.env_from) return t('content.from.nobody')
  return `${t(`content.side.${m.env}`)} · ${t(`content.from.${m.env_from}`)}`
}

// The choices for a pack stay for its next version.
const keyOf = (m: ModEntry) => m.project_id ?? m.filename
const storageKey = () => `server-pack:${id.value}`
function saved(): Partial<Saved> {
  try { return JSON.parse(localStorage.getItem(storageKey()) ?? '{}') ?? {} } catch { return {} }
}
watch([picked, excluded, included, startFiles], () => {
  if (!ready.value) return
  const own = mods.value.filter(m => picked.value.has(m.filename) !== m.keep).map(m => [keyOf(m), !m.keep])
  const state: Saved = { mods: Object.fromEntries(own), excluded: [...excluded.value], included: [...included.value], startFiles: startFiles.value }
  localStorage.setItem(storageKey(), JSON.stringify(state))
}, { deep: true })

async function load() {
  const of = id.value
  ready.value = false
  loading.value = true
  error.value = null
  try {
    // The sides come first: looking them up fills in what the list shows.
    const [found, plan] = await Promise.all([invoke<Instance>('get_instance', { id: of }), invoke<ServerMod[]>('server_mods', { instanceId: of })])
    const list = await invoke<ModEntry[]>('list_mods', { instanceId: of })
    if (of !== id.value) return
    const byFile = new Map(plan.map(one => [one.filename, one]))
    const before = saved()
    instance.value = found
    mods.value = list.flatMap(m => byFile.has(m.filename) ? [{ ...m, ...byFile.get(m.filename)! }] : [])
    picked.value = new Set(mods.value.filter(m => before.mods?.[keyOf(m)] ?? m.keep).map(m => m.filename))
    excluded.value = new Set(before.excluded ?? [...NOT_IN_PACKS, ...CLIENT_FILES])
    included.value = new Set(before.included ?? [])
    startFiles.value = before.startFiles ?? true
    await nextTick()
    ready.value = true
  } catch (e) {
    if (of === id.value) error.value = errorText(e)
  } finally {
    if (of === id.value) loading.value = false
  }
}

async function exportPack() {
  const name = instance.value?.name.replace(/[^\w.\- ]+/g, '_').trim() || 'instance'
  try {
    const dest = await save({ defaultPath: `${name} server.zip`, filters: [{ name: t('export.server'), extensions: ['zip'] }] })
    if (typeof dest !== 'string') return
    exporting.value = true
    const left = mods.value.filter(m => !picked.value.has(m.filename)).map(m => `mods/${m.filename}`)
    await invoke('export_server_pack', {
      id: id.value, dest, exclude: [...excluded.value, ...left], include: [...included.value], startFiles: startFiles.value && hasLoader.value,
    })
    toast.add({ title: t('serverPack.done'), description: startFiles.value && hasLoader.value ? t('serverPack.doneHint') : undefined, color: 'success' })
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    exporting.value = false
  }
}

let unlisten: UnlistenFn | undefined
onMounted(async () => {
  void load()
  // Exporting another instance while this window is open.
  unlisten = await listen<string>('server-pack://instance', (event) => {
    if (event.payload === id.value || exporting.value) return
    id.value = event.payload
    search.value = ''
    void load()
  })
})
onBeforeUnmount(() => unlisten?.())
</script>
