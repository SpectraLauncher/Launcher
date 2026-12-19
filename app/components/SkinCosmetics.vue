<template>
  <div>
    <div class="rounded-xl bg-muted px-4 py-3">
      <p class="flex items-center gap-2 text-sm font-medium text-highlighted">
        {{ $t('skins.cosmetics.title') }}
        <UBadge color="neutral" variant="subtle" size="sm" :label="`${$t('skins.cosmetics.beta')} · ${COSMETICS_VERSION}`" />
      </p>
      <p class="mt-0.5 max-w-[75ch] text-[13px] text-muted">{{ $t('skins.cosmetics.desc') }}</p>
      <p class="mt-2 flex items-start gap-2 text-[13px]" :class="instances.length ? 'text-toned' : 'text-muted'">
        <UIcon :name="instances.length ? 'i-lucide-gamepad-2' : 'i-lucide-info'" class="mt-0.5 size-4 shrink-0" />
        <span class="min-w-0">{{ instances.length ? $t('skins.cosmetics.worksIn', { names: instances.map(i => i.name).join(', ') }) : $t('skins.cosmetics.noInstances') }}</span>
      </p>
    </div>

    <p v-if="error" role="alert" class="mt-4 flex flex-wrap items-center gap-3 text-[13px] text-error">
      {{ error }}
      <UButton size="sm" color="neutral" variant="soft" icon="i-lucide-refresh-cw" :label="$t('common.retry')" @click="emit('retry')" />
    </p>

    <div v-if="loading && !items.length" class="mt-7 grid grid-cols-[repeat(auto-fill,minmax(132px,1fr))] gap-3">
      <div v-for="n in 4" :key="n" class="aspect-[4/5] animate-pulse rounded-xl bg-muted" />
    </div>

    <div v-else-if="!signedIn" class="mt-6 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-default px-4 py-3">
      <p class="min-w-0 flex-1 text-[13px] text-toned">{{ $t('skins.cosmetics.signedOut') }}</p>
      <UButton size="sm" icon="i-lucide-log-in" :label="$t('skins.cosmetics.signIn')" @click="emit('signIn')" />
    </div>

    <p v-else-if="!available" class="mt-6 text-[13px] text-muted">{{ $t('skins.cosmetics.unavailable') }}</p>

    <template v-else>
      <p v-if="offline" role="status" class="mt-4 flex items-start gap-2 text-[13px] text-muted">
        <UIcon name="i-lucide-cloud-off" class="mt-0.5 size-4 shrink-0" />
        {{ $t('skins.cosmetics.offline') }}
      </p>
      <p v-if="!items.length" class="mt-6 text-[13px] text-muted">{{ $t('skins.cosmetics.empty') }}</p>

      <div v-else class="mt-6 flex flex-wrap items-center gap-3">
        <UInput v-model="query" icon="i-lucide-search" size="sm" class="w-56" :placeholder="$t('skins.cosmetics.search')" :aria-label="$t('skins.cosmetics.search')" />
        <div role="group" :aria-label="$t('skins.cosmetics.filterLabel')" class="flex flex-wrap gap-1.5">
          <UButton
            v-for="f in filters"
            :key="f"
            size="sm"
            :color="filter === f ? 'primary' : 'neutral'"
            :variant="filter === f ? 'soft' : 'ghost'"
            :aria-pressed="filter === f"
            :label="$t(`skins.cosmetics.filters.${f}`)"
            @click="() => { filter = f }"
          />
        </div>
      </div>
      <p v-if="items.length && !visibleSlots.length" class="mt-6 text-[13px] text-muted">{{ $t('skins.cosmetics.noMatch') }}</p>

      <section v-for="slot in visibleSlots" :key="slot" class="mt-7">
        <div class="mb-3 flex flex-wrap items-center gap-x-3 gap-y-1">
          <h2 :id="`slot-${slot}`" class="text-[15px] font-semibold text-highlighted">{{ $t(`skins.cosmetics.slots.${slot}`) }}</h2>
          <UButton
            v-if="customizable(slot)"
            size="xs"
            color="neutral"
            variant="ghost"
            icon="i-lucide-sliders-horizontal"
            :disabled="locked"
            :aria-expanded="editing === wornIn(slot)"
            :label="$t('skins.cosmetics.options.customize', { name: customizable(slot)!.title })"
            @click="toggleOptions(slot)"
          />
        </div>
        <DecorationOptions
          v-if="editing && editing === wornIn(slot) && customizable(slot)"
          :key="editing"
          class="mb-4"
          :item="customizable(slot)!"
          :saved="settings[editing]"
          :saving="saving"
          @preview="emit('preview', editing!, $event)"
          @save="save"
          @close="close"
        />
        <div role="group" :aria-labelledby="`slot-${slot}`" class="grid grid-cols-[repeat(auto-fill,minmax(132px,1fr))] gap-3">
          <button type="button" :aria-pressed="!wornIn(slot)" :disabled="locked" :class="[CARD, wornIn(slot) ? CARD_OFF : CARD_ON]" @click="wear(slot, null)">
            <span class="flex aspect-square w-full items-center justify-center"><UIcon name="i-lucide-ban" class="size-7 text-dimmed" /></span>
            <span class="w-full truncate text-[13px] text-toned">{{ $t('skins.cosmetics.none') }}</span>
          </button>
          <div v-for="c in shown(slot)" :key="c.id" class="group relative">
            <button
              type="button"
              :aria-pressed="forSale(c) ? undefined : worn.includes(c.id)"
              :aria-haspopup="forSale(c) ? 'dialog' : undefined"
              :aria-label="forSale(c) ? $t('skins.cosmetics.buy', { name: c.title, price: price(c) }) : undefined"
              :disabled="locked || (forSale(c) && loading)"
              :class="[CARD, 'size-full', worn.includes(c.id) ? CARD_ON : CARD_OFF]"
              @click="forSale(c) ? purchase = c : wear(slot, c.id)"
            >
              <img v-if="pictures[c.id]" :src="pictures[c.id]" alt="" class="aspect-square w-full object-contain" draggable="false">
              <span v-else class="aspect-square w-full rounded-lg" :class="{ 'animate-pulse bg-elevated': pictures[c.id] === undefined }" />
              <span class="w-full truncate text-[13px] font-medium text-highlighted" :title="c.title">{{ c.title }}</span>
              <UIcon v-if="worn.includes(c.id) && !forSale(c)" name="i-lucide-circle-check" class="absolute top-2 right-2 size-4.5 text-primary" />
              <span v-if="forSale(c)" class="absolute top-2 right-2 flex items-center gap-1 rounded-md bg-elevated px-1.5 py-0.5 text-xs font-medium text-highlighted tabular-nums" :title="$t('skins.cosmetics.buy', { name: c.title, price: price(c) })">
                <UIcon name="i-lucide-shopping-bag" class="size-3" />{{ price(c) }}
              </span>
            </button>
            <button
              type="button"
              :aria-pressed="favourites.includes(c.id)"
              :aria-label="$t(favourites.includes(c.id) ? 'skins.cosmetics.unfavourite' : 'skins.cosmetics.favourite')"
              :title="$t(favourites.includes(c.id) ? 'skins.cosmetics.unfavourite' : 'skins.cosmetics.favourite')"
              class="absolute top-1.5 left-1.5 flex size-7 items-center justify-center rounded-md transition-opacity hover:bg-elevated focus-visible:opacity-100"
              :class="favourites.includes(c.id) ? 'text-warning' : 'text-dimmed opacity-0 group-hover:opacity-100'"
              @click="toggleFavourite(c.id)"
            >
              <UIcon name="i-lucide-star" class="size-4" />
            </button>
          </div>
        </div>
      </section>
      <DecorationCheckout
        v-model="purchase"
        :picture="purchase && pictures[purchase.id]"
        :price="purchase ? price(purchase) : ''"
        :owned="owned"
        :offline="offline"
        :loading="loading || saving"
        @refresh="emit('retry')"
        @wear="wearPurchased"
      />
    </template>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'

const props = defineProps<{
  items: WardrobeItem[]
  worn: string[]
  owned: string[]
  instances: { id: string, name: string }[]
  skin: { skin: string, model: 'classic' | 'slim' } | null
  error: string
  loading: boolean
  signedIn: boolean
  available: boolean
  offline: boolean
  saving: boolean
  settings: Record<string, DecorationSettings>
}>()
const emit = defineEmits<{
  wear: [worn: string[], slot: CosmeticSlot]
  configure: [id: string, settings: DecorationSettings]
  /** Shows options in the preview before they are saved; null puts the saved look back. */
  preview: [id: string, settings: DecorationSettings | null]
  retry: []
  signIn: []
}>()

const CARD = 'relative flex flex-col items-center gap-2 rounded-xl border p-3 text-center transition-colors disabled:cursor-not-allowed'
const CARD_ON = 'border-primary bg-primary/10'
const CARD_OFF = 'border-default bg-muted enabled:hover:border-(--ui-border-accented) enabled:hover:bg-elevated'

const purchase = ref<WardrobeItem | null>(null)
watch(() => props.signedIn, signedIn => { if (!signedIn) purchase.value = null })
const { locale } = useI18n()
const currency = computed(() => new Intl.NumberFormat(locale.value, { style: 'currency', currency: 'EUR' }))
const forSale = (item: WardrobeItem) => (item.priceMinor ?? 0) > 0 && !props.owned.includes(item.id)
const price = (item: WardrobeItem) => currency.value.format((item.priceMinor ?? 0) / 100)

function wearPurchased(item: WardrobeItem) {
  if (!props.owned.includes(item.id) || locked.value) return
  if (filter.value === 'forSale') filter.value = 'all'
  wear(item.slot, item.id)
}

/** Saving needs the website; offline the wardrobe only shows the last copy. */
const locked = computed(() => props.offline || props.saving)
const slots = computed(() => COSMETIC_SLOTS.filter(slot => props.items.some(item => item.slot === slot)))
const slotOf = (id: string) => props.items.find(c => c.id === id)?.slot
const wornIn = (slot: CosmeticSlot) => props.worn.find(id => slotOf(id) === slot)

function wear(slot: CosmeticSlot, id: string | null) {
  if (locked.value || wornIn(slot) === (id ?? undefined)) return
  const rest = props.worn.filter(w => slotOf(w) !== slot)
  emit('wear', id ? [...rest, id] : rest, slot)
}

/** The worn decoration of a slot, when it has options to change. */
function customizable(slot: CosmeticSlot) {
  const item = props.items.find(c => c.id === wornIn(slot))
  return item && isConfigurable(item) ? item : undefined
}
const editing = ref<string | null>(null)
function toggleOptions(slot: CosmeticSlot) {
  const id = wornIn(slot)
  if (editing.value === id) close()
  else if (id) editing.value = id
}
function close() {
  if (editing.value) emit('preview', editing.value, null)
  editing.value = null
}
function save(settings: DecorationSettings) {
  emit('configure', editing.value!, settings)
  editing.value = null
}
watch(() => props.worn, worn => { if (editing.value && !worn.includes(editing.value)) close() })

const FILTERS = ['all', 'owned', 'favourites', 'worn', 'forSale'] as const
type Filter = typeof FILTERS[number]
const query = ref('')
const filter = ref<Filter>('all')
/** Owned and for sale only mean something once a decoration costs money. */
const filters = computed(() => FILTERS.filter(f => (f !== 'owned' && f !== 'forSale') || props.items.some(forSale)))
watch(filters, list => { if (!list.includes(filter.value)) filter.value = 'all' })

const FAVOURITES = 'spectra:cosmetic-favourites'
const favourites = ref<string[]>((() => {
  try { return JSON.parse(localStorage.getItem(FAVOURITES) ?? '[]') }
  catch { return [] }
})())
function toggleFavourite(id: string) {
  favourites.value = favourites.value.includes(id) ? favourites.value.filter(f => f !== id) : [...favourites.value, id]
  localStorage.setItem(FAVOURITES, JSON.stringify(favourites.value))
}

function matches(item: WardrobeItem) {
  const text = query.value.trim().toLowerCase()
  if (text && !item.title.toLowerCase().includes(text)) return false
  switch (filter.value) {
    case 'owned': return !forSale(item)
    case 'favourites': return favourites.value.includes(item.id)
    case 'worn': return props.worn.includes(item.id)
    case 'forSale': return forSale(item)
    default: return true
  }
}
const shown = (slot: CosmeticSlot) => props.items.filter(item => item.slot === slot && matches(item))
const visibleSlots = computed(() => slots.value.filter(slot => shown(slot).length))

const thumbs = useCosmeticThumb()
/** Missing while it loads, empty when there is none. */
const pictures = reactive<Record<string, string>>({})
/** Drawn locally on the player's skin, so stale once the skin changes. The site's renders are not. */
const drawn = new Set<string>()
const pending = new Set<string>()
let drawnFor: typeof props.skin = null

/** The website's render of a published decoration, else one drawn here on the player's skin. */
async function load(item: WardrobeItem, skin: typeof props.skin) {
  pending.add(item.id)
  const hash = bundleHash(item.assetUrl)
  const site = hash ? await invoke<string>('cosmetic_render', { hash }).catch(() => '') : ''
  if (site) pictures[item.id] = site
  else if (skin) {
    const picture = await thumbs.render(item.id, skin.skin, skin.model).catch(() => '')
    if (props.skin === skin) {
      drawn.add(item.id)
      pictures[item.id] = picture
    }
  }
  pending.delete(item.id)
}

watch(() => [props.skin, props.items] as const, ([skin, items]) => {
  if (skin && drawnFor !== skin) {
    drawnFor = skin
    for (const id of drawn) delete pictures[id]
    drawn.clear()
    pending.clear()
  }
  for (const item of items) if (pictures[item.id] === undefined && !pending.has(item.id)) load(item, skin)
}, { immediate: true })
</script>
