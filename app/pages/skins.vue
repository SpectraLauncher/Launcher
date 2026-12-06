<template>
  <div class="flex h-full flex-col">
    <div class="flex min-h-0 flex-1">
      <section class="flex w-[360px] shrink-0 flex-col gap-4 border-r border-default px-6 pt-7 pb-6" :aria-label="$t('skins.title')">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <h1 class="min-w-0 truncate text-[22px] font-semibold tracking-[-0.01em] text-highlighted">{{ $t('skins.heading') }}</h1>
          <AddonSlot name="skins.header" />
        </div>

        <SkinStage ref="stage" :skin="shown" :name="nickname" :cape="previewCape?.url ?? null" :worn="worn" />

        <div class="shrink-0">
          <p class="truncate text-[15px] font-semibold text-highlighted">{{ shownName }}</p>
          <p class="mt-0.5 truncate text-[13px] text-muted">{{ wearing }}</p>
        </div>

        <div v-if="selectedSavedSkin" role="radiogroup" :aria-label="$t('skins.model')" class="flex shrink-0 rounded-lg bg-muted p-0.5 ring ring-default ring-inset">
          <button
            v-for="m in (['classic', 'slim'] as const)"
            :key="m"
            type="button"
            role="radio"
            :aria-checked="selectedSavedSkin.model === m"
            class="flex-1 rounded-md py-1 text-[13px] font-medium transition-colors"
            :class="selectedSavedSkin.model === m ? 'bg-accented text-highlighted' : 'text-muted hover:text-highlighted'"
            @click="setModel(m)"
          >
            {{ $t(`skins.${m}`) }}
          </button>
        </div>

        <div class="flex shrink-0 gap-2">
          <UButton
            v-if="canApply"
            size="lg"
            block
            class="flex-1"
            :loading="applying"
            :disabled="!isMicrosoft"
            :label="$t('skins.apply')"
            @click="applySelected"
          />
          <span v-else class="flex flex-1 items-center gap-2 text-sm text-toned">
            <template v-if="selectedSavedActive"><UIcon name="i-lucide-circle-check" class="size-4.5 text-primary" />{{ $t('skins.inUse') }}</template>
          </span>
          <UButton
            icon="i-lucide-brush"
            color="neutral"
            variant="soft"
            size="lg"
            square
            :disabled="!shown"
            :loading="openingEditor"
            :aria-label="$t('skins.editOnline')"
            :title="$t('skins.editOnline')"
            @click="editOnline"
          />
        </div>
      </section>

      <div class="flex min-w-0 flex-1 flex-col">
        <div role="tablist" class="flex shrink-0 gap-1 border-b border-default px-7 pt-4">
          <button
            v-for="item in TABS"
            :id="`skins-tab-${item.key}`"
            :key="item.key"
            type="button"
            role="tab"
            :aria-selected="tab === item.key"
            aria-controls="skins-panel"
            class="-mb-px flex items-center gap-1.5 border-b-2 px-3 py-2.5 text-sm font-medium transition-colors"
            :class="tab === item.key ? 'border-primary text-highlighted' : 'border-transparent text-muted hover:text-highlighted'"
            @click="tab = item.key"
          >
            <UIcon :name="item.icon" class="size-4" />
            {{ $t(`skins.tabs.${item.key}`) }}
          </button>
        </div>

        <div id="skins-panel" role="tabpanel" :aria-labelledby="`skins-tab-${tab}`" class="min-h-0 flex-1 overflow-y-auto px-8 pt-6 pb-10">
          <div class="max-w-[1040px]">
            <template v-if="tab === 'skins'">
              <section>
                <h2 class="mb-3 text-[15px] font-semibold text-highlighted">{{ $t('skins.saved') }}</h2>
                <div class="grid grid-cols-[repeat(auto-fill,minmax(116px,1fr))] gap-3">
                  <button
                    type="button"
                    class="flex min-h-36 flex-col items-center justify-center gap-2 rounded-xl border border-dashed p-3 text-center transition-colors"
                    :class="dragOver ? 'border-primary bg-primary/10 text-primary' : 'border-(--ui-border-accented) text-muted hover:border-primary hover:text-primary'"
                    @click="pickFile"
                  >
                    <UIcon name="i-lucide-plus" class="size-6" />
                    <span class="text-[13px] leading-tight">{{ $t('skins.addHint') }}</span>
                  </button>

                  <template v-if="savedLoading">
                    <div v-for="n in 4" :key="`sk-${n}`" class="h-36 animate-pulse rounded-xl bg-muted" />
                  </template>

                  <div
                    v-for="s in saved"
                    :key="s.id"
                    class="group relative rounded-xl border transition-colors"
                    :class="selected.kind === 'saved' && selected.id === s.id ? 'border-primary bg-primary/10' : 'border-default bg-muted hover:border-(--ui-border-accented) hover:bg-elevated'"
                  >
                    <button type="button" class="flex w-full flex-col items-center gap-2 rounded-xl p-3" :aria-pressed="selected.kind === 'saved' && selected.id === s.id" @click="previewSaved(s)">
                      <img v-if="savedBust[s.id]" :src="savedBust[s.id]" class="h-24 w-full object-contain" alt="" draggable="false">
                      <span v-else class="h-24 w-full rounded-lg bg-elevated" :class="{ 'animate-pulse': savedBust[s.id] === undefined }" />
                      <span class="w-full truncate text-center text-[13px] text-toned" :title="s.name">{{ s.name }}</span>
                    </button>
                    <UIcon v-if="s.active" name="i-lucide-circle-check" class="pointer-events-none absolute top-2 left-2 size-4.5 text-primary" :aria-label="$t('skins.inUse')" :title="$t('skins.inUse')" />
                    <UButton
                      icon="i-lucide-trash-2"
                      size="xs"
                      color="neutral"
                      variant="ghost"
                      class="absolute top-1.5 right-1.5 bg-muted opacity-0 group-hover:opacity-100 hover:text-error focus-visible:opacity-100"
                      :class="{ 'text-error opacity-100': confirming === s.id }"
                      :label="confirming === s.id ? $t('skins.removeConfirm') : undefined"
                      :aria-label="`${$t('common.remove')}: ${s.name}`"
                      :title="$t('common.remove')"
                      @click="remove(s)"
                      @blur="confirming = ''"
                    />
                  </div>
                </div>
                <p v-if="!savedLoading && !saved.length" class="mt-3 text-[13px] text-muted">{{ $t('skins.noSaved') }}</p>
              </section>

              <section class="mt-8">
                <h2 class="mb-3 text-[15px] font-semibold text-highlighted">{{ $t('skins.defaults') }}</h2>
                <p v-if="!defaults.length" class="text-[13px] text-muted">{{ $t('skins.defaultsEmpty') }}</p>
                <div class="grid grid-cols-[repeat(auto-fill,minmax(116px,1fr))] gap-3">
                  <button
                    v-for="d in defaults"
                    :key="d.name"
                    type="button"
                    class="flex flex-col items-center gap-2 rounded-xl border p-3 transition-colors"
                    :class="selected.kind === 'default' && selected.name === d.name ? 'border-primary bg-primary/10' : 'border-default bg-muted hover:border-(--ui-border-accented) hover:bg-elevated'"
                    :aria-pressed="selected.kind === 'default' && selected.name === d.name"
                    @click="previewDefault(d)"
                  >
                    <img v-if="defaultBust[d.name]" :src="defaultBust[d.name]" class="h-24 w-full object-contain" alt="" draggable="false">
                    <span v-else class="h-24 w-full rounded-lg bg-elevated" :class="{ 'animate-pulse': defaultBust[d.name] === undefined }" />
                    <span class="w-full truncate text-center text-[13px] text-toned">{{ d.name }}</span>
                  </button>
                </div>
              </section>
            </template>

            <template v-else-if="tab === 'capes'">
              <p class="mb-5 max-w-[75ch] text-[13px] text-muted">{{ $t(isMicrosoft ? 'skins.capesDesc' : 'skins.capesDemo') }}</p>
              <p v-if="capesError" role="alert" class="mb-4 flex flex-wrap items-center gap-3 text-[13px] text-error">
                {{ capesError }}
                <UButton size="sm" color="neutral" variant="soft" icon="i-lucide-refresh-cw" :label="$t('common.retry')" @click="loadCapes" />
              </p>
              <div v-if="capesLoading" class="grid grid-cols-[repeat(auto-fill,minmax(116px,1fr))] gap-3">
                <div v-for="n in 3" :key="`cape-sk-${n}`" class="h-48 animate-pulse rounded-xl bg-muted" />
              </div>
              <div v-else-if="isMicrosoft && !capesError" role="radiogroup" :aria-label="$t('skins.capes')" class="grid grid-cols-[repeat(auto-fill,minmax(116px,1fr))] gap-3">
                <button
                  type="button"
                  role="radio"
                  :aria-checked="!previewCape"
                  :disabled="savingCape"
                  class="relative flex flex-col items-center gap-2 rounded-xl border p-3 transition-colors"
                  :class="!previewCape ? 'border-primary bg-primary/10' : 'border-default bg-muted hover:border-(--ui-border-accented) hover:bg-elevated'"
                  @click="previewOf(null)"
                >
                  <span class="flex h-36 w-full items-center justify-center"><UIcon name="i-lucide-ban" class="size-7 text-dimmed" /></span>
                  <span class="text-[13px] text-toned">{{ $t('skins.noCape') }}</span>
                  <UIcon v-if="!activeCape" name="i-lucide-circle-check" class="absolute top-2 right-2 size-4.5 text-primary" :aria-label="$t('skins.inUse')" :title="$t('skins.inUse')" />
                </button>
                <button
                  v-for="c in capes"
                  :key="c.id"
                  type="button"
                  role="radio"
                  :aria-checked="previewCape?.id === c.id"
                  :disabled="savingCape"
                  class="relative flex flex-col items-center gap-2 rounded-xl border p-3 transition-colors"
                  :class="previewCape?.id === c.id ? 'border-primary bg-primary/10' : 'border-default bg-muted hover:border-(--ui-border-accented) hover:bg-elevated'"
                  @click="previewOf(c)"
                >
                  <span class="aspect-[10/16] h-36 rounded-sm" :style="capeStyle(c.url)" />
                  <span class="w-full truncate text-center text-[13px] text-toned" :title="c.alias">{{ c.alias }}</span>
                  <UIcon v-if="c.active" name="i-lucide-circle-check" class="absolute top-2 right-2 size-4.5 text-primary" :aria-label="$t('skins.inUse')" :title="$t('skins.inUse')" />
                </button>
              </div>
              <p v-if="isMicrosoft && !capesLoading && !capesError && !capes.length" class="mt-3 text-[13px] text-muted">{{ $t('skins.capesEmpty') }}</p>
              <p v-if="previewCape && worn.some(id => cosmeticSlot(id) === 'back')" class="mt-4 text-[13px] text-muted">{{ $t('skins.capeHidden') }}</p>
            </template>

            <SkinOutfits
              v-else-if="tab === 'outfits'"
              :items="wardrobe.items"
              :worn="worn"
              :owned="wardrobe.owned"
              :settings="wardrobe.settings"
              :ready="wardrobe.signedIn && wardrobe.available"
              :locked="wardrobe.offline || cosmeticsSaving"
              :error="cosmeticsError"
              @apply="(next, options) => save(next, options)"
            />
            <SkinCosmetics
              v-else
              :items="wardrobe.items"
              :worn="worn"
              :owned="wardrobe.owned"
              :instances="cosmeticInstances"
              :loading="cosmeticsLoading"
              :signed-in="wardrobe.signedIn"
              :available="wardrobe.available"
              :offline="wardrobe.offline"
              :saving="cosmeticsSaving"
              :skin="shown"
              :error="cosmeticsError"
              :settings="wardrobe.settings"
              @wear="wear"
              @configure="configure"
              @preview="previewOptions"
              @retry="loadCosmetics"
              @sign-in="spectra.login()"
              @buy="buyCosmetic"
            />
          </div>
        </div>

        <!-- On every tab: a cape tried on is not worn until it is saved. -->
        <div v-if="capePending" class="flex shrink-0 flex-wrap items-center justify-end gap-x-3 gap-y-2 border-t border-default bg-muted px-8 py-3" role="status">
          <p class="min-w-0 flex-1 text-sm wrap-anywhere" :class="saveError ? 'text-error' : 'text-toned'">{{ saveError || $t('skins.capePreview', { name: previewCape?.alias ?? $t('skins.noCape') }) }}</p>
          <UButton color="neutral" variant="ghost" :disabled="savingCape" :label="$t('common.cancel')" @click="triedCape = undefined" />
          <UButton :loading="savingCape" :label="$t('skins.saveCape')" @click="saveCape" />
        </div>
      </div>
    </div>

    <div v-if="!isMicrosoft" class="shrink-0 border-t border-default bg-muted px-8 py-4">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div class="flex min-w-0 items-start gap-3">
          <UIcon name="i-lucide-info" class="mt-0.5 size-5 shrink-0 text-muted" />
          <div class="min-w-0">
            <p class="text-sm font-semibold text-highlighted">{{ $t('skins.demoTitle') }}</p>
            <p class="text-sm text-muted">{{ $t('skins.demoDesc') }}</p>
          </div>
        </div>
        <UButton icon="i-simple-icons-microsoft" color="neutral" variant="soft" :loading="signingIn" :label="$t('skins.signIn')" @click="signIn" />
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import type { UnlistenFn } from '@tauri-apps/api/event'
import type { SavedSkin, PlayerSkin } from '~/types/launcher'

const account = useAccountStore()
const toast = useToast()
const { t } = useI18n()

const isMicrosoft = computed(() => account.activeAccount?.kind === 'microsoft')
const nickname = computed(() => account.activeAccount?.username ?? 'Player')

interface Cape { id: string, url: string, alias: string, active: boolean }
interface DefaultSkin { name: string, model: 'classic' | 'slim', path: string | null, url: string | null }

const capes = ref<Cape[]>([])
const capesLoading = ref(false)
const capesError = ref('')
const savingCape = ref(false)
/** The cape tried on in the preview: null for none at all, undefined while nothing is. */
const triedCape = ref<string | null>()
const saveError = ref('')
watch(triedCape, () => { saveError.value = '' })
const activeCape = computed(() => capes.value.find(c => c.active) ?? null)
const previewCape = computed(() => triedCape.value === undefined
  ? activeCape.value
  : capes.value.find(c => c.id === triedCape.value) ?? null)
const capePending = computed(() => (previewCape.value?.id ?? null) !== (activeCape.value?.id ?? null))

const defaults = ref<DefaultSkin[]>([])
const defaultRaw = reactive<Record<string, string>>({})
const defaultBust = reactive<Record<string, string>>({})

const bust = useSkinBust()
const saved = ref<SavedSkin[]>([])
const savedLoading = ref(true)
const savedRaw = reactive<Record<string, string>>({})
const savedBust = reactive<Record<string, string>>({})
const selected = ref<{ kind: 'player' | 'saved' | 'default', id?: string, name?: string }>({ kind: 'player' })
const applying = ref(false)
const signingIn = ref(false)
const dragOver = ref(false)

const selectedSavedSkin = computed(() =>
  selected.value.kind === 'saved' ? saved.value.find(s => s.id === selected.value.id) : undefined,
)
const selectedSavedActive = computed(() => !!selectedSavedSkin.value?.active)
const canApply = computed(() => selected.value.kind === 'default' || (selected.value.kind === 'saved' && !selectedSavedActive.value))

type Tab = 'skins' | 'capes' | 'cosmetics' | 'outfits'
const TABS: { key: Tab, icon: string }[] = [
  { key: 'skins', icon: 'i-lucide-shirt' },
  { key: 'capes', icon: 'i-lucide-flag' },
  { key: 'cosmetics', icon: 'i-lucide-sparkles' },
  { key: 'outfits', icon: 'i-lucide-bookmark' },
]
const tab = useState<Tab>('skins-tab', () => 'skins')
const stage = ref<{ turn: (toBack: boolean) => void } | null>(null)

const shown = ref<{ skin: string, model: 'classic' | 'slim' } | null>(null)

function loadIntoViewer(skin: string, model: 'classic' | 'slim') {
  shown.value = { skin, model }
}

const shownName = computed(() => selected.value.kind === 'player' ? nickname.value : selected.value.name ?? nickname.value)
const wearing = computed(() => {
  const list = worn.value.map(id => wardrobe.value.items.find(item => item.id === id)?.title ?? id)
  if (previewCape.value) list.unshift(previewCape.value.alias)
  return list.length ? list.join(', ') : t('skins.nothingWorn')
})

// --- cosmetics -------------------------------------------------------------------
interface Wardrobe {
  signedIn: boolean
  available: boolean
  offline: boolean
  items: WardrobeItem[]
  wear: string[]
  revision: number
  looks: Record<string, CosmeticLook>
  owned: string[]
  settings: Record<string, DecorationSettings>
  instances: { id: string, name: string }[]
}
const wardrobe = ref<Wardrobe>({ signedIn: false, available: false, offline: false, items: [], wear: [], revision: 0, looks: {}, owned: [], settings: {}, instances: [] })
const worn = ref<string[]>([])
const cosmeticInstances = computed(() => wardrobe.value.instances)
const cosmeticsError = ref('')
const cosmeticsLoading = ref(false)
const cosmeticsSaving = ref(false)
const spectra = useSpectraAccount()
const { looks: cosmeticLooks } = useCosmeticLooks()

function showWardrobe(state: Wardrobe) {
  registerCosmetics(state.items)
  wardrobe.value = state
  worn.value = state.wear
  // The preview draws them as the website wardrobe styles them, offline too.
  if (state.signedIn) cosmeticLooks.value = state.looks
}

let loads = 0
/** Always the account signed in now: a reply for an earlier one is dropped. */
async function loadCosmetics() {
  const load = ++loads
  cosmeticsError.value = ''
  cosmeticsLoading.value = true
  try {
    const state = await invoke<Wardrobe>('get_cosmetics')
    if (load === loads) showWardrobe(state)
  } catch (e) {
    if (load === loads) cosmeticsError.value = errorText(e)
  } finally {
    if (load === loads) cosmeticsLoading.value = false
  }
}

/** Bought in the browser: read the wardrobe again when the launcher gets focus back. */
let buying = false
function buyCosmetic(item: WardrobeItem) {
  buying = true
  void openExternal(`${SPECTRA_SITE}/decorations/${encodeURIComponent(item.slug ?? item.id)}`).catch(() => {})
}
function boughtMaybe() {
  if (!buying) return
  buying = false
  loadCosmetics()
}
onMounted(() => window.addEventListener('focus', boughtMaybe))
onBeforeUnmount(() => window.removeEventListener('focus', boughtMaybe))

function wear(next: string[], slot: CosmeticSlot) {
  // Wings, tails and capes are behind the player.
  stage.value?.turn(next.length > worn.value.length && (slot === 'back' || slot === 'tail' || slot === 'cloak'))
  return save(next)
}

/** One decoration's options, saved with those of everything else worn, which the website replaces together. */
function configure(id: string, options: DecorationSettings) {
  const all = Object.fromEntries(worn.value.filter(w => w !== id && wardrobe.value.settings[w]).map(w => [w, wardrobe.value.settings[w]!]))
  if (Object.keys(options).length) all[id] = options
  return save(worn.value, all)
}

function previewOptions(id: string, options: DecorationSettings | null) {
  const item = wardrobe.value.items.find(i => i.id === id)
  const looks = { ...wardrobe.value.looks }
  if (item && options) looks[id] = settingsLook(item, options)
  cosmeticLooks.value = looks
}

/** Without options the website keeps the ones it has. */
async function save(next: string[], settings?: Record<string, DecorationSettings>) {
  const before = worn.value
  worn.value = next
  cosmeticsError.value = ''
  cosmeticsSaving.value = true
  try {
    showWardrobe(await invoke<Wardrobe>('set_cosmetics', { wear: next, revision: wardrobe.value.revision, settings }))
  } catch (e) {
    worn.value = before
    cosmeticLooks.value = wardrobe.value.looks
    // Changed on the website or in another window since it was read: show that outfit instead.
    const conflict = (e as { code?: string })?.code === 'conflict'
    if (conflict) await loadCosmetics()
    cosmeticsError.value = conflict ? t('skins.cosmetics.conflict') : errorText(e)
  } finally {
    cosmeticsSaving.value = false
  }
}

// Signed in, out, or into another account: never the previous account's wardrobe.
watch(() => spectra.user.value?.id, (now, before) => {
  if (now === before) return
  showWardrobe({ ...wardrobe.value, signedIn: false, items: [], wear: [], revision: 0, looks: {}, owned: [], settings: {} })
  loadCosmetics()
})

const openingEditor = ref(false)

async function editOnline() {
  if (!shown.value) return
  openingEditor.value = true
  try {
    await invoke('open_skin_editor', { skin: shown.value.skin, model: shown.value.model })
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    openingEditor.value = false
  }
}

async function skinDataUrl(d: DefaultSkin): Promise<string> {
  if (defaultRaw[d.name]) return defaultRaw[d.name]!
  const data = d.path
    ? await invoke<string>('read_image_data_url', { path: d.path })
    : await invoke<string>('fetch_skin_data_url', { url: d.url })
  defaultRaw[d.name] = data
  return data
}

async function loadCapes() {
  capesError.value = ''
  triedCape.value = undefined
  if (!isMicrosoft.value) {
    capes.value = []
    return
  }
  capesLoading.value = true
  try {
    capes.value = await invoke<Cape[]>('get_player_capes')
  } catch (e) {
    capes.value = []
    capesError.value = errorText(e)
  } finally {
    capesLoading.value = false
  }
}

function previewOf(c: Cape | null) {
  triedCape.value = c?.id ?? null
  stage.value?.turn(!!c)
}

async function saveCape() {
  if (!isMicrosoft.value || savingCape.value || !capePending.value) return
  const id = previewCape.value?.id ?? null
  savingCape.value = true
  saveError.value = ''
  try {
    await invoke('set_active_cape', { capeId: id })
    capes.value = capes.value.map(x => ({ ...x, active: x.id === id }))
    triedCape.value = undefined
    toast.add({ title: t('skins.capeSet'), color: 'success' })
  } catch (e) {
    // Still tried on, so saving can be tried again. Said beside the button,
    // which a toast would cover.
    saveError.value = errorText(e)
  } finally {
    savingCape.value = false
  }
}

function capeStyle(url: string) {
  return {
    backgroundImage: `url(${url})`,
    backgroundSize: '640% 200%',
    backgroundPosition: '1.85% 6.25%',
    backgroundRepeat: 'no-repeat',
    imageRendering: 'pixelated' as const,
  }
}

watch(isMicrosoft, loadCapes)

async function setModel(model: 'classic' | 'slim') {
  const s = selectedSavedSkin.value
  if (!s || s.model === model) return
  s.model = model
  try {
    await invoke('set_skin_model', { id: s.id, model })
    const data = savedRaw[s.id] ?? (await invoke<string>('get_skin_data_url', { id: s.id }))
    savedRaw[s.id] = data
    savedBust[s.id] = await bust.render(data, model)
    loadIntoViewer(data, model)
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

async function showPlayer() {
  selected.value = { kind: 'player' }
  const fallback = defaults.value[0]
  if (!isMicrosoft.value || !account.activeAccount) {
    if (fallback) loadIntoViewer(await skinDataUrl(fallback), fallback.model)
    return
  }
  try {
    const ps = await invoke<PlayerSkin>('get_player_skin', { uuid: account.activeAccount.uuid })
    loadIntoViewer(ps.skin, ps.slim ? 'slim' : 'classic')
  } catch {
    if (fallback) loadIntoViewer(await skinDataUrl(fallback), fallback.model)
  }
}

async function initPlayerSkin() {
  if (!isMicrosoft.value || !account.activeAccount) {
    await showPlayer()
    return
  }
  try {
    const s = await invoke<SavedSkin>('import_player_skin', {
      uuid: account.activeAccount.uuid,
      name: nickname.value,
    })
    await loadSaved()
    const imported = saved.value.find(x => x.id === s.id)
    if (imported) await previewSaved(imported)
    else await showPlayer()
  } catch {
    await showPlayer()
  }
}

async function previewSaved(s: SavedSkin) {
  selected.value = { kind: 'saved', id: s.id, name: s.name }
  try {
    const data = savedRaw[s.id] ?? (await invoke<string>('get_skin_data_url', { id: s.id }))
    savedRaw[s.id] = data
    loadIntoViewer(data, s.model)
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

async function previewDefault(d: DefaultSkin) {
  selected.value = { kind: 'default', name: d.name }
  try {
    loadIntoViewer(await skinDataUrl(d), d.model)
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

async function loadDefaults() {
  try {
    defaults.value = await invoke<DefaultSkin[]>('list_default_skins')
  } catch {
    defaults.value = []
  }
  for (const d of defaults.value) {
    if (defaultBust[d.name]) continue
    try {
      defaultBust[d.name] = await bust.render(await skinDataUrl(d), d.model)
    } catch {
      defaultBust[d.name] = ''
    }
  }
}

async function applySelected() {
  if (!isMicrosoft.value) {
    toast.add({ title: t('skins.loginHint'), color: 'error' })
    return
  }
  if (!canApply.value || !shown.value) return
  applying.value = true
  try {
    let id = selected.value.id
    if (selected.value.kind === 'default') {
      // Only saved skins can be sent to the account, so it joins them first.
      const { skin, model } = shown.value
      const kept = await invoke<SavedSkin>('save_skin_png', { name: selected.value.name, model, dataUrl: skin })
      id = kept.id
    }
    await invoke('apply_skin', { id })
    toast.add({ title: t('skins.applied'), color: 'success' })
    await loadSaved()
    const now = saved.value.find(s => s.id === id)
    if (now) selected.value = { kind: 'saved', id: now.id, name: now.name }
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    applying.value = false
  }
}

async function signIn() {
  signingIn.value = true
  try {
    await account.login()
    await loadCapes()
    await initPlayerSkin()
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    signingIn.value = false
  }
}

async function loadSaved() {
  try {
    saved.value = await invoke<SavedSkin[]>('list_skins')
  } finally {
    savedLoading.value = false
  }
  for (const s of saved.value) {
    if (savedBust[s.id]) continue
    try {
      const data = await invoke<string>('get_skin_data_url', { id: s.id })
      savedRaw[s.id] = data
      savedBust[s.id] = await bust.render(data, s.model)
    } catch {
      savedBust[s.id] = ''
    }
  }
}

function baseName(path: string): string {
  const file = path.replace(/\\/g, '/').split('/').pop() ?? 'skin.png'
  return file.replace(/\.png$/i, '')
}

async function addFromPath(path: string) {
  if (!path.toLowerCase().endsWith('.png')) return
  try {
    await invoke<SavedSkin>('save_skin', { name: baseName(path), model: 'classic', sourcePath: path })
    await loadSaved()
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

async function pickFile() {
  const selectedPath = await open({ multiple: false, directory: false, filters: [{ name: 'Skin', extensions: ['png'] }] })
  if (typeof selectedPath === 'string') await addFromPath(selectedPath)
}

const confirming = ref('')
async function remove(s: SavedSkin) {
  if (confirming.value !== s.id) {
    confirming.value = s.id
    return
  }
  confirming.value = ''
  try {
    await invoke('delete_skin', { id: s.id })
    delete savedRaw[s.id]
    delete savedBust[s.id]
    if (selected.value.id === s.id) await showPlayer()
    await loadSaved()
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

let unlistenDrop: UnlistenFn | null = null

onMounted(async () => {
  if (!account.accounts.length) await account.load()

  loadCosmetics()
  await loadDefaults()
  await loadSaved()
  await initPlayerSkin()
  await loadCapes()

  unlistenDrop = await getCurrentWebview().onDragDropEvent((event) => {
    const p = event.payload
    if (p.type === 'over' || p.type === 'enter') dragOver.value = true
    else if (p.type === 'leave') dragOver.value = false
    else if (p.type === 'drop') {
      dragOver.value = false
      for (const path of p.paths) addFromPath(path)
    }
  })
})

onBeforeUnmount(() => unlistenDrop?.())
</script>
