<template>
  <div class="flex h-full min-h-0">
    <section class="flex min-w-0 flex-1 flex-col px-6 pt-6">
      <div class="mb-3 flex flex-wrap items-center gap-x-4 gap-y-2">
        <h2 class="mr-auto text-[15px] font-semibold whitespace-nowrap text-highlighted">{{ $t('create.import.fromLauncher') }}</h2>
        <UInput
          v-if="found.length > 6"
          v-model="query"
          icon="i-lucide-search"
          size="sm"
          variant="soft"
          class="max-w-52 flex-[1_1_7rem]"
          :placeholder="$t('library.search')"
          :aria-label="$t('library.search')"
        />
        <UButton
          size="sm"
          color="neutral"
          variant="ghost"
          icon="i-lucide-refresh-cw"
          square
          :loading="scanning"
          :aria-label="$t('content.refresh')"
          :title="$t('content.refresh')"
          @click="scan"
        />
      </div>

      <div v-if="launchers.length > 1" class="mb-3 flex flex-wrap gap-1.5" role="radiogroup" :aria-label="$t('create.import.fromLauncher')">
        <button
          v-for="l in [null, ...launchers]"
          :key="l ?? 'all'"
          type="button"
          role="radio"
          :aria-checked="only === l"
          class="h-8 rounded-full px-3.5 text-[13px] font-medium transition-colors"
          :class="only === l ? 'bg-primary text-inverted' : 'bg-elevated text-toned hover:bg-accented hover:text-highlighted'"
          @click="only = l"
        >
          {{ l ? LAUNCHERS[l] : $t('create.import.all') }}
          <span class="ml-1 tabular-nums opacity-75">{{ l ? found.filter(i => i.launcher === l).length : found.length }}</span>
        </button>
      </div>

      <p v-if="failed?.what === 'scan'" role="alert" class="mb-3 text-[13px] text-error">{{ failed.message }}</p>

      <div class="min-h-0 flex-1 overflow-y-auto rounded-t-xl border border-b-0 border-default">
        <div v-if="scanning && !found.length" aria-hidden="true">
          <div v-for="n in 6" :key="n" class="flex items-center gap-3 border-b border-muted px-4 py-3">
            <div class="flex-1 space-y-2">
              <div class="h-3.5 w-1/3 animate-pulse rounded bg-elevated" />
              <div class="h-3 w-1/5 animate-pulse rounded bg-elevated" />
            </div>
          </div>
        </div>

        <div v-else-if="!found.length" class="flex flex-col items-center gap-2 px-6 py-14 text-center">
          <UIcon name="i-lucide-folder-search" class="size-10 text-dimmed" />
          <p class="text-sm font-medium text-highlighted">{{ $t('create.import.none') }}</p>
          <p class="max-w-[46ch] text-[13px] text-muted">{{ $t('create.import.noneHint') }}</p>
        </div>

        <p v-else-if="!shown.length" class="px-6 py-14 text-center text-sm text-muted">{{ $t('library.noResults') }}</p>

        <ul v-else>
          <li v-for="i in shown" :key="i.path" class="flex items-center gap-3 border-b border-muted px-4 py-2.5">
            <div class="min-w-0 flex-1">
              <p class="truncate font-medium text-highlighted">{{ i.name }}</p>
              <p class="mt-0.5 truncate text-[13px] tabular-nums text-muted">
                {{ i.mc_version ? `${loaderLabel((i.loader ?? 'vanilla') as LoaderType)} ${i.mc_version}` : $t('create.import.unknownVersion') }}
              </p>
              <p v-if="failed?.what === i.path" role="alert" class="mt-1 text-[13px] text-error">{{ failed.message }}</p>
            </div>
            <span class="shrink-0 rounded-md bg-elevated px-2 py-0.5 text-xs text-muted ring-1 ring-inset ring-(--ui-border)">{{ LAUNCHERS[i.launcher] }}</span>
            <UButton
              size="sm"
              color="neutral"
              variant="soft"
              class="shrink-0"
              :label="$t('create.import.importBtn')"
              :aria-label="`${$t('create.import.importBtn')}: ${i.name}`"
              :loading="working === i.path"
              :disabled="!i.mc_version || (!!working && working !== i.path)"
              @click="importExternal(i)"
            />
          </li>
        </ul>
      </div>
    </section>

    <aside class="flex w-[300px] shrink-0 flex-col gap-7 overflow-y-auto border-l border-default bg-muted p-6 min-[1000px]:w-[330px]">
      <form @submit.prevent="redeem">
        <label for="share-code" class="text-[15px] font-semibold text-highlighted">{{ $t('create.import.fromCode') }}</label>
        <p class="mt-1 mb-3 text-[13px] text-muted">{{ $t('create.import.fromCodeDesc') }}</p>
        <UInput
          id="share-code"
          v-model="shareCode"
          placeholder="ABC123"
          maxlength="80"
          autocomplete="off"
          spellcheck="false"
          :ui="{ base: 'font-mono' }"
          class="w-full"
        />
        <UButton
          ref="codeButton"
          type="submit"
          block
          color="neutral"
          variant="soft"
          class="mt-2"
          icon="i-lucide-share-2"
          :label="$t('create.import.useCode')"
          :loading="working === 'code'"
          :disabled="shareCode.trim().length < 6 || (!!working && working !== 'code')"
        />
        <p v-if="failed?.what === 'code'" role="alert" class="mt-2 text-[13px] text-error">{{ failed.message }}</p>
      </form>

      <div>
        <h2 class="text-[15px] font-semibold text-highlighted">{{ $t('create.import.fromFile') }}</h2>
        <p class="mt-1 mb-3 text-[13px] text-muted">{{ $t('create.import.fromFileDesc') }} {{ $t('create.import.drop') }}</p>
        <UButton
          block
          color="neutral"
          variant="soft"
          icon="i-lucide-file-archive"
          :label="$t('create.import.chooseFile')"
          :loading="working === 'file'"
          :disabled="!!working && working !== 'file'"
          @click="chooseFile"
        />
        <p v-if="failed?.what === 'file'" role="alert" class="mt-2 text-[13px] text-error">{{ failed.message }}</p>
      </div>

      <div v-if="working" role="status" class="mt-auto">
        <p class="mb-2 flex justify-between gap-3 text-[13px] text-toned">
          <span class="truncate">{{ $t('create.import.working') }}</span>
          <span v-if="progress.total" class="shrink-0 tabular-nums">{{ progress.current }} / {{ progress.total }}</span>
        </p>
        <UProgress size="sm" :model-value="progress.total ? progress.current : undefined" :max="progress.total || 100" />
        <p class="mt-2 text-[13px] text-muted">{{ $t('create.import.keepOpen') }}</p>
      </div>
    </aside>
  </div>
</template>

<script setup lang="ts">
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import type { ExternalInstance, Instance, LoaderType, ShareImportResult } from '~/types/launcher'
import type { ContentInstalled } from '~/composables/useContentWindow'

const props = defineProps<{ code: string }>()
const emit = defineEmits<{ busy: [boolean], created: [ContentInstalled] }>()
const localModsWarning = useLocalModsWarning()

const LAUNCHERS: Record<ExternalInstance['launcher'], string> = {
  prism: 'Prism',
  curseforge: 'CurseForge',
  modrinth: 'Modrinth',
}

/** What is being imported: an instance's path, 'code', 'file' or nothing. */
const working = ref<string | null>(null)
/** The message and what it belongs to, so it is shown next to the thing that failed. */
const failed = ref<{ what: string, message: string } | null>(null)
const progress = reactive({ current: 0, total: 0 })

async function run(what: string, work: () => Promise<ContentInstalled | null>) {
  if (working.value) return
  working.value = what
  failed.value = null
  Object.assign(progress, { current: 0, total: 0 })
  emit('busy', true)
  try {
    const result = await work()
    if (result) {
      emit('created', result)
      return
    }
  } catch (e) {
    failed.value = { what, message: errorText(e) }
  }
  working.value = null
  emit('busy', false)
}

// --- other launchers ---------------------------------------------------------
const found = ref<ExternalInstance[]>([])
const scanning = ref(false)
const query = ref('')
const only = ref<ExternalInstance['launcher'] | null>(null)

const launchers = computed(() =>
  (Object.keys(LAUNCHERS) as ExternalInstance['launcher'][]).filter(l => found.value.some(i => i.launcher === l)))
const shown = computed(() => found.value.filter(i =>
  (!only.value || i.launcher === only.value) && i.name.toLowerCase().includes(query.value.trim().toLowerCase())))

async function scan() {
  scanning.value = true
  failed.value = null
  try {
    found.value = await invoke<ExternalInstance[]>('detect_external_instances')
    if (only.value && !launchers.value.includes(only.value)) only.value = null
  } catch (e) {
    failed.value = { what: 'scan', message: errorText(e) }
  } finally {
    scanning.value = false
  }
}

const importExternal = (i: ExternalInstance) => run(i.path, async () => ({
  instance: await invoke<Instance>('import_external_instance', {
    name: i.name,
    gameDir: i.game_dir,
    mcVersion: i.mc_version,
    loader: i.loader,
    loaderVersion: i.loader_version,
  }),
}))

// --- code ----------------------------------------------------------------------
const shareCode = ref('')
const codeButton = ref<{ $el: HTMLElement } | null>(null)
// A code that came with a link is one Enter away from being used.
watch(() => props.code, (code) => {
  if (!code) return
  shareCode.value = code
  nextTick(() => codeButton.value?.$el.focus())
}, { immediate: true, flush: 'post' })
// A refused code says nothing about the one being typed now.
watch(shareCode, () => { if (failed.value?.what === 'code') failed.value = null })

function redeem() {
  const code = shareCode.value.trim()
  if (code.length < 6) return
  return run('code', async () => {
    const res = await invoke<ShareImportResult | null>('import_share', {
      code,
      warning: localModsWarning('install'),
    })
    if (!res) return null
    return { instance: res.instance, failed: res.failed, needsCurseforge: res.needs_curseforge }
  })
}

// --- file ------------------------------------------------------------------------
const importPath = (path: string) => run('file', async () => ({
  instance: await invoke<Instance>('import_file', { path, nameOverride: null }),
}))

async function chooseFile() {
  try {
    const selected = await openDialog({
      multiple: false,
      directory: false,
      filters: [{ name: 'Modpack', extensions: ['mrpack', 'zip'] }],
    })
    if (typeof selected === 'string') await importPath(selected)
  } catch (e) {
    failed.value = { what: 'file', message: errorText(e) }
  }
}

defineExpose({ importPath })

let unlisten: UnlistenFn | null = null
onMounted(async () => {
  scan()
  unlisten = await listen<{ current: number, total: number }>('modrinth://modpack-progress', (e) => {
    if (working.value) Object.assign(progress, { current: e.payload.current, total: e.payload.total })
  })
})
onBeforeUnmount(() => unlisten?.())
</script>
