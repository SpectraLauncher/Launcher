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

      <section v-for="slot in slots" :key="slot" class="mt-7">
        <h2 :id="`slot-${slot}`" class="mb-3 text-[15px] font-semibold text-highlighted">{{ $t(`skins.cosmetics.slots.${slot}`) }}</h2>
        <div role="radiogroup" :aria-labelledby="`slot-${slot}`" class="grid grid-cols-[repeat(auto-fill,minmax(132px,1fr))] gap-3">
          <button type="button" role="radio" :aria-checked="!wornIn(slot)" :disabled="locked" :class="[CARD, wornIn(slot) ? CARD_OFF : CARD_ON]" @click="wear(slot, null)">
            <span class="flex aspect-square w-full items-center justify-center"><UIcon name="i-lucide-ban" class="size-7 text-dimmed" /></span>
            <span class="w-full truncate text-[13px] text-toned">{{ $t('skins.cosmetics.none') }}</span>
          </button>
          <button
            v-for="c in items.filter(c => c.slot === slot)"
            :key="c.id"
            type="button"
            role="radio"
            :aria-checked="worn.includes(c.id)"
            :aria-description="forSale(c) ? $t('skins.cosmetics.buy', { price: price(c) }) : undefined"
            :disabled="locked && !forSale(c)"
            :class="[CARD, worn.includes(c.id) ? CARD_ON : CARD_OFF]"
            @click="forSale(c) ? emit('buy', c) : wear(slot, c.id)"
          >
            <img v-if="pictures[c.id]" :src="pictures[c.id]" alt="" class="aspect-square w-full object-contain" draggable="false">
            <span v-else class="aspect-square w-full rounded-lg" :class="{ 'animate-pulse bg-elevated': pictures[c.id] === undefined }" />
            <span class="w-full truncate text-[13px] font-medium text-highlighted" :title="c.title">{{ c.title }}</span>
            <UIcon v-if="worn.includes(c.id) && !forSale(c)" name="i-lucide-circle-check" class="absolute top-2 right-2 size-4.5 text-primary" />
            <span v-if="forSale(c)" class="absolute top-2 right-2 flex items-center gap-1 rounded-md bg-elevated px-1.5 py-0.5 text-[11px] font-medium text-toned" :title="$t('skins.cosmetics.buy', { price: price(c) })">
              <UIcon name="i-lucide-lock" class="size-3" />{{ price(c) }}
            </span>
          </button>
        </div>
      </section>
    </template>
  </div>
</template>

<script setup lang="ts">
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
}>()
const emit = defineEmits<{ wear: [worn: string[], slot: CosmeticSlot], retry: [], signIn: [], buy: [item: WardrobeItem] }>()

const CARD = 'relative flex flex-col items-center gap-2 rounded-xl border p-3 text-center transition-colors disabled:cursor-not-allowed'
const CARD_ON = 'border-primary bg-primary/10'
const CARD_OFF = 'border-default bg-muted enabled:hover:border-(--ui-border-accented) enabled:hover:bg-elevated'

/** Paid and not bought: the card opens the website to buy it instead of wearing it. */
const forSale = (item: WardrobeItem) => Boolean(item.priceMinor) && !props.owned.includes(item.id)
const price = (item: WardrobeItem) => new Intl.NumberFormat(undefined, { style: 'currency', currency: 'EUR' }).format((item.priceMinor ?? 0) / 100)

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

const thumbs = useCosmeticThumb()
/** Missing while it is being drawn, empty when it could not be. */
const pictures = reactive<Record<string, string>>({})
let drawnFor: typeof props.skin = null
watch(() => [props.skin, props.items] as const, async ([skin, items]) => {
  if (!skin) return
  if (drawnFor !== skin) {
    drawnFor = skin
    for (const id in pictures) delete pictures[id]
  }
  for (const { id } of items) {
    if (pictures[id] !== undefined) continue
    const picture = await thumbs.render(id, skin.skin, skin.model).catch(() => '')
    if (props.skin !== skin) return
    pictures[id] = picture
  }
}, { immediate: true })
</script>
