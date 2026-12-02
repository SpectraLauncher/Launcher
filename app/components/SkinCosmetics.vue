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

    <section v-for="slot in COSMETIC_SLOTS" :key="slot" class="mt-7">
      <h2 :id="`slot-${slot}`" class="mb-3 text-[15px] font-semibold text-highlighted">{{ $t(`skins.cosmetics.slots.${slot}`) }}</h2>
      <div role="radiogroup" :aria-labelledby="`slot-${slot}`" class="grid grid-cols-[repeat(auto-fill,minmax(132px,1fr))] gap-3">
        <button type="button" role="radio" :aria-checked="!wornIn(slot)" :class="[CARD, wornIn(slot) ? CARD_OFF : CARD_ON]" @click="wear(slot, null)">
          <span class="flex aspect-square w-full items-center justify-center"><UIcon name="i-lucide-ban" class="size-7 text-dimmed" /></span>
          <span class="w-full truncate text-[13px] text-toned">{{ $t('skins.cosmetics.none') }}</span>
        </button>
        <button
          v-for="c in COSMETICS.filter(c => c.slot === slot)"
          :key="c.id"
          type="button"
          role="radio"
          :aria-checked="worn.includes(c.id)"
          :class="[CARD, worn.includes(c.id) ? CARD_ON : CARD_OFF]"
          @click="wear(slot, c.id)"
        >
          <img v-if="pictures[c.id]" :src="pictures[c.id]" alt="" class="aspect-square w-full object-contain" draggable="false">
          <span v-else class="aspect-square w-full rounded-lg" :class="{ 'animate-pulse bg-elevated': pictures[c.id] === undefined }" />
          <span class="w-full truncate text-[13px] font-medium text-highlighted">{{ $t(`skins.cosmetics.items.${c.id}`) }}</span>
          <UIcon v-if="worn.includes(c.id)" name="i-lucide-circle-check" class="absolute top-2 right-2 size-4.5 text-primary" />
        </button>
      </div>
    </section>
  </div>
</template>

<script setup lang="ts">
const props = defineProps<{
  worn: CosmeticId[]
  instances: { id: string, name: string }[]
  skin: { skin: string, model: 'classic' | 'slim' } | null
  error: string
}>()
const emit = defineEmits<{ wear: [worn: CosmeticId[], slot: CosmeticSlot], retry: [] }>()

const CARD = 'relative flex flex-col items-center gap-2 rounded-xl border p-3 text-center transition-colors'
const CARD_ON = 'border-primary bg-primary/10'
const CARD_OFF = 'border-default bg-muted hover:border-(--ui-border-accented) hover:bg-elevated'

const slotOf = (id: CosmeticId) => COSMETICS.find(c => c.id === id)?.slot
const wornIn = (slot: CosmeticSlot) => props.worn.find(id => slotOf(id) === slot)

function wear(slot: CosmeticSlot, id: CosmeticId | null) {
  if (wornIn(slot) === (id ?? undefined)) return
  const rest = props.worn.filter(w => slotOf(w) !== slot)
  emit('wear', id ? [...rest, id] : rest, slot)
}

const thumbs = useCosmeticThumb()
/** Missing while it is being drawn, empty when it could not be. */
const pictures = reactive<Partial<Record<CosmeticId, string>>>({})
watch(() => props.skin, async (skin) => {
  if (!skin) return
  for (const { id } of COSMETICS) {
    const picture = await thumbs.render(id, skin.skin, skin.model).catch(() => '')
    if (props.skin !== skin) return
    pictures[id] = picture
  }
}, { immediate: true })
</script>
