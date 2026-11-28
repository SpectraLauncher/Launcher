<template>
  <form class="flex h-full min-h-0" @submit.prevent="submit">
    <div class="flex min-w-0 flex-1 flex-col px-6 pt-6">
      <fieldset>
        <legend class="mb-3 text-[15px] font-semibold text-highlighted">{{ $t('create.custom.loader') }}</legend>
        <div class="grid grid-cols-5 gap-2">
          <label
            v-for="l in LOADERS"
            :key="l"
            class="relative flex cursor-pointer min-[1000px]:min-h-17 flex-col rounded-xl border px-3 py-2.5 transition-colors has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-primary"
            :class="loader === l
              ? 'border-primary bg-primary/10'
              : 'border-default bg-muted hover:border-(--ui-border-accented) hover:bg-elevated'"
          >
            <input :checked="loader === l" type="radio" name="loader" :value="l" class="sr-only" @change="chooseLoader(l)">
            <span class="flex items-center gap-1.5 font-semibold" :class="state(l) === 'no' && loader !== l ? 'text-muted' : 'text-highlighted'">
              {{ loaderLabel(l) }}
              <UIcon v-if="loader === l" name="i-lucide-check" class="ml-auto size-4 shrink-0 text-primary" />
            </span>
            <span class="mt-0.5 text-xs leading-snug text-muted" :class="{ 'max-[1000px]:hidden': !tileStatus(l) }">{{ tileStatus(l) || $t(`create.loaders.${l}`) }}</span>
          </label>
        </div>
      </fieldset>

      <fieldset class="mt-6 flex min-h-0 flex-1 flex-col">
        <div class="mb-3 flex flex-wrap items-center gap-x-4 gap-y-2">
          <legend class="contents">
            <span class="mr-auto text-[15px] font-semibold whitespace-nowrap text-highlighted">{{ $t('create.custom.gameVersion') }}</span>
          </legend>
          <USwitch v-model="snapshots" size="sm" :label="$t('create.custom.snapshots')" />
          <UInput
            v-model="query"
            icon="i-lucide-search"
            size="sm"
            variant="soft"
            class="max-w-52 flex-[1_1_7rem]"
            :placeholder="$t('create.custom.searchVersion')"
            :aria-label="$t('create.custom.searchVersion')"
            @keydown.enter.prevent="shown.length === 1 && chooseVersion(shown[0]!)"
          />
        </div>

        <p v-if="note" role="status" class="mb-3 flex items-start gap-2 rounded-lg bg-elevated px-3 py-2 text-[13px] text-toned">
          <UIcon name="i-lucide-info" class="mt-0.5 size-4 shrink-0 text-dimmed" />
          {{ note }}
        </p>

        <div ref="listEl" class="min-h-0 flex-1 overflow-y-auto rounded-t-xl border border-b-0 border-default">
          <div v-if="loadingVersions && !versions.length" aria-hidden="true">
            <div v-for="n in 9" :key="n" class="flex h-11 items-center border-b border-muted px-4">
              <div class="h-3.5 w-20 animate-pulse rounded bg-elevated" />
            </div>
          </div>

          <div v-else-if="versionsError" class="flex flex-col items-center gap-3 px-6 py-12 text-center">
            <p class="max-w-[50ch] text-sm text-muted">{{ versionsError }}</p>
            <UButton color="neutral" variant="soft" icon="i-lucide-refresh-cw" :label="$t('common.retry')" @click="loadVersions" />
          </div>

          <div v-else-if="!shown.length" class="px-6 py-12 text-center">
            <template v-if="ruledOut">
              <p class="text-sm font-medium text-highlighted">{{ $t('create.custom.notSupported', { loader: loaderLabel(loader), v: ruledOut }) }}</p>
              <div class="mt-3 flex flex-wrap justify-center gap-2">
                <UButton
                  v-for="l in loadersFor(ruledOut)"
                  :key="l"
                  color="neutral"
                  variant="soft"
                  size="sm"
                  :label="$t('create.custom.useInstead', { loader: loaderLabel(l), v: ruledOut })"
                  @click="use(l, ruledOut)"
                />
              </div>
            </template>
            <p v-else class="text-sm text-muted">{{ $t(snapshots ? 'create.custom.noMatch' : 'create.custom.noMatchReleases', { q: query }) }}</p>
          </div>

          <template v-else>
            <label
              v-for="v in shown"
              :key="v"
              :data-version="v"
              class="relative flex h-11 cursor-pointer items-center justify-between gap-3 border-b border-muted px-4 transition-colors [content-visibility:auto] has-focus-visible:outline-2 has-focus-visible:-outline-offset-2 has-focus-visible:outline-primary"
              :class="mcVersion === v ? 'bg-primary/10' : 'hover:bg-muted'"
            >
              <input :checked="mcVersion === v" type="radio" name="mc-version" :value="v" class="sr-only" @change="chooseVersion(v)" @click="chooseVersion(v)">
              <span class="font-medium tabular-nums" :class="mcVersion === v ? 'text-highlighted' : 'text-default'">{{ v }}</span>
              <span class="flex items-center gap-2 text-[13px] text-muted">
                {{ supportOf(support, loader, v) === 'beta' ? $t('create.custom.betaOnly') : '' }}
                <UIcon v-if="mcVersion === v" name="i-lucide-check" class="size-4 text-primary" />
              </span>
            </label>
          </template>
        </div>
      </fieldset>
    </div>

    <aside class="flex w-[300px] shrink-0 flex-col border-l border-default bg-muted min-[1000px]:w-[330px]">
      <div class="min-h-0 flex-1 overflow-y-auto p-6">
        <UDropdownMenu :items="iconMenu" :content="{ align: 'start' }">
          <button
            type="button"
            class="group relative size-28 shrink-0 overflow-hidden rounded-2xl bg-accented ring-1 ring-(--ui-border) outline-offset-2 hover:ring-(--ui-border-accented)"
            :aria-label="$t('create.custom.editIcon')"
          >
            <img v-if="icon.preview" :src="icon.preview" alt="" class="size-full object-cover">
            <span v-else class="flex size-full items-center justify-center pb-7 text-5xl font-semibold text-highlighted">{{ instanceInitial({ name: finalName }) }}</span>
            <span class="absolute inset-x-0 bottom-0 flex items-center justify-center gap-1.5 border-t border-default bg-elevated py-1.5 text-xs font-medium text-highlighted">
              <UIcon name="i-lucide-pencil" class="size-3.5" />
              {{ $t('create.custom.editIconShort') }}
            </span>
          </button>
        </UDropdownMenu>
        <IconEditorModal v-model:open="drawing" @saved="useDrawnIcon" />

        <label for="create-name" class="mt-5 mb-1.5 block text-[13px] font-medium text-toned">{{ $t('create.custom.name') }}</label>
        <UInput id="create-name" v-model="name" maxlength="64" :placeholder="suggestedName" class="w-full" />

        <dl class="mt-6 text-sm">
          <div class="flex items-center justify-between gap-3 border-t border-default py-2.5">
            <dt class="text-muted">Minecraft</dt>
            <dd class="truncate font-medium tabular-nums text-highlighted">{{ mcVersion || '—' }}</dd>
          </div>
          <div class="flex items-center justify-between gap-3 border-t border-default py-2.5">
            <dt class="text-muted">{{ $t('create.custom.loader') }}</dt>
            <dd class="font-medium text-highlighted">{{ loaderLabel(loader) }}</dd>
          </div>
          <div v-if="loader !== 'vanilla'" class="border-t border-default py-2.5">
            <dt class="mb-1.5 text-muted">{{ $t('create.custom.loaderVersion') }}</dt>
            <dd>
              <div v-if="loaderError" class="space-y-2">
                <p class="text-[13px] text-error">{{ loaderError }}</p>
                <UButton size="xs" color="neutral" variant="soft" icon="i-lucide-refresh-cw" :label="$t('common.retry')" @click="loadBuilds" />
              </div>
              <USelectMenu
                v-else
                v-model="build"
                :items="buildItems"
                value-key="value"
                :loading="loadingBuilds"
                :disabled="!buildItems.length"
                :placeholder="loadingBuilds ? $t('common.loading') : '—'"
                :aria-label="$t('create.custom.loaderVersion')"
                class="w-full tabular-nums"
              />
            </dd>
          </div>
        </dl>
      </div>

      <div class="shrink-0 p-6 pt-3">
        <p v-if="error" role="alert" class="mb-3 text-[13px] text-error">{{ error }}</p>
        <UButton
          type="submit"
          size="lg"
          block
          :loading="submitting"
          :disabled="!ready"
          :label="$t('create.title')"
        />
      </div>
    </aside>
  </form>
</template>

<script setup lang="ts">
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { invoke } from '@tauri-apps/api/core'
import type { Loader, LoaderType } from '~/types/launcher'
import type { ContentInstalled } from '~/composables/useContentWindow'
import type { LoaderVersion } from '~/composables/useMinecraftMeta'

const emit = defineEmits<{ busy: [boolean], created: [ContentInstalled] }>()

const LOADERS: LoaderType[] = ['vanilla', 'fabric', 'neoforge', 'forge', 'quilt']

const meta = useMinecraftMeta()
const instances = useInstancesStore()
const { t } = useI18n()

const loader = ref<LoaderType>('vanilla')
const mcVersion = ref('')
/** The version last picked by hand; a loader that runs it gets it back. */
const wanted = ref('')
/** Why the version moved without being picked, until the next choice. */
const note = ref('')
const error = ref<string | null>(null)

// --- game versions -----------------------------------------------------------
const versions = ref<string[]>([])
const support = ref<LoaderSupport>({})
const snapshots = ref(false)
const query = ref('')
const loadingVersions = ref(false)
const versionsError = ref<string | null>(null)
const listEl = ref<HTMLElement | null>(null)

const supported = computed(() => versions.value.filter(v => supportOf(support.value, loader.value, v) !== 'no'))
const matches = (v: string) => v.toLowerCase().includes(query.value.trim().toLowerCase())
const shown = computed(() => supported.value.filter(matches))
/** The searched version, when it exists and only the loader rules it out. */
const ruledOut = computed(() => {
  const q = query.value.trim().toLowerCase()
  return q ? versions.value.find(v => v.toLowerCase() === q) ?? versions.value.find(matches) ?? '' : ''
})
const loadersFor = (v: string) => LOADERS.filter(l => ['yes', 'beta'].includes(supportOf(support.value, l, v)))
const state = (l: LoaderType) => supportOf(support.value, l, mcVersion.value)

function tileStatus(l: LoaderType) {
  if (loader.value === l || !mcVersion.value) return ''
  if (state(l) === 'no') return t('create.custom.notFor', { v: mcVersion.value })
  return state(l) === 'beta' ? t('create.custom.betaFor', { v: mcVersion.value }) : ''
}

function settle() {
  const picked = pickVersion(support.value, loader.value, versions.value, wanted.value)
  note.value = wanted.value && picked && picked !== wanted.value
    ? t('create.custom.switched', { loader: loaderLabel(loader.value), from: wanted.value, to: picked })
    : ''
  mcVersion.value = picked
}

async function loadVersions() {
  const withSnapshots = snapshots.value
  loadingVersions.value = true
  versionsError.value = null
  try {
    const [list, loaders] = await Promise.all([
      meta.getMinecraftVersions(withSnapshots),
      meta.getLoaderSupport().catch(() => support.value),
    ])
    if (withSnapshots !== snapshots.value) return
    support.value = loaders
    versions.value = list.map(v => v.id)
    const hidden = wanted.value && !versions.value.includes(wanted.value) ? wanted.value : ''
    if (hidden || !wanted.value) wanted.value = versions.value[0] ?? ''
    settle()
    if (hidden) note.value = t('create.custom.snapshotHidden', { from: hidden, to: mcVersion.value })
  } catch (e) {
    versionsError.value = errorText(e)
  } finally {
    loadingVersions.value = false
  }
}

function chooseLoader(l: LoaderType) {
  loader.value = l
  settle()
  nextTick(() => listEl.value?.querySelector(`[data-version="${CSS.escape(mcVersion.value)}"]`)?.scrollIntoView({ block: 'nearest' }))
}

function chooseVersion(v: string) {
  wanted.value = v
  note.value = ''
  mcVersion.value = v
}

function use(l: LoaderType, v: string) {
  wanted.value = v
  query.value = ''
  chooseLoader(l)
}

watch(snapshots, loadVersions)
onMounted(loadVersions)

// --- loader build --------------------------------------------------------------
const builds = ref<LoaderVersion[]>([])
const build = ref('')
const loadingBuilds = ref(false)
const loaderError = ref<string | null>(null)

const recommended = computed(() => (builds.value.find(b => b.stable) ?? builds.value[0])?.version ?? '')
const buildItems = computed(() => builds.value.map(b => ({
  value: b.version,
  label: b.version === recommended.value ? `${b.version} (${t('create.custom.recommended')})` : b.version,
})))

let buildsFor = 0
async function loadBuilds() {
  const ticket = ++buildsFor
  builds.value = []
  build.value = ''
  loaderError.value = null
  loadingBuilds.value = false
  if (loader.value === 'vanilla' || !mcVersion.value) return
  loadingBuilds.value = true
  try {
    const list = await meta.getLoaderVersions(loader.value, mcVersion.value)
    if (ticket !== buildsFor) return
    builds.value = list
    build.value = recommended.value
    if (!list.length) loaderError.value = t('create.custom.notSupported', { loader: loaderLabel(loader.value), v: mcVersion.value })
  } catch (e) {
    if (ticket === buildsFor) loaderError.value = errorText(e)
  } finally {
    if (ticket === buildsFor) loadingBuilds.value = false
  }
}

// Whatever went wrong belonged to the previous combination.
watch([loader, mcVersion], () => {
  error.value = null
  loadBuilds()
})

// --- name and icon -------------------------------------------------------------
const name = ref('')
const suggestedName = computed(() => `${loaderLabel(loader.value)} ${mcVersion.value}`.trim())
const finalName = computed(() => name.value.trim() || suggestedName.value)

const icon = reactive({ path: null as string | null, data: null as string | null, preview: null as string | null })
const drawing = ref(false)

const iconMenu = computed(() => [[
  { label: t('iconEditor.create'), icon: 'i-lucide-palette', onSelect: () => { drawing.value = true } },
  { label: t('create.custom.chooseIcon'), icon: 'i-lucide-upload', onSelect: chooseIcon },
  ...(icon.preview
    ? [{ label: t('create.custom.removeIcon'), icon: 'i-lucide-x', onSelect: () => setIcon(null, null, null) }]
    : []),
]])

function setIcon(path: string | null, data: string | null, preview: string | null) {
  Object.assign(icon, { path, data, preview })
}
const useDrawnIcon = (dataUrl: string) => setIcon(null, dataUrl, dataUrl)

async function chooseIcon() {
  try {
    const selected = await openDialog({
      multiple: false,
      directory: false,
      filters: [{ name: 'Image', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'svg'] }],
    })
    if (typeof selected === 'string') setIcon(selected, null, await invoke<string>('read_image_data_url', { path: selected }))
  } catch (e) {
    error.value = errorText(e)
  }
}

// --- create ----------------------------------------------------------------------
const submitting = ref(false)
const ready = computed(() => !!mcVersion.value && (loader.value === 'vanilla' || !!build.value))

async function submit() {
  if (!ready.value || submitting.value) return
  submitting.value = true
  error.value = null
  emit('busy', true)
  try {
    const instance = await instances.create({
      name: finalName.value,
      mcVersion: mcVersion.value,
      loader: (loader.value === 'vanilla' ? { type: 'vanilla' } : { type: loader.value, version: build.value }) as Loader,
      iconSourcePath: icon.path,
    })
    // The instance exists from here on: a failed icon is worth a notice, not a second try.
    let warning: string | undefined
    if (icon.data) {
      await invoke('set_instance_icon_data', { id: instance.id, dataUrl: icon.data }).catch((e) => { warning = errorText(e) })
    }
    emit('created', { instance, warning })
  } catch (e) {
    error.value = errorText(e)
    submitting.value = false
    emit('busy', false)
  }
}
</script>
