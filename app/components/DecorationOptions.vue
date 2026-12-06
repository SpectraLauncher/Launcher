<template>
  <div class="grid gap-4 rounded-xl border border-default bg-muted p-4">
    <fieldset v-if="presets.length > 1" class="grid gap-2">
      <legend class="mb-2 text-xs text-muted">{{ $t('skins.cosmetics.options.design') }}</legend>
      <div class="flex flex-wrap gap-1.5">
        <UButton v-for="p in presets" :key="p.id" size="sm" :color="state.cape === p.id ? 'primary' : 'neutral'" :variant="state.cape === p.id ? 'soft' : 'outline'" :aria-pressed="state.cape === p.id" :label="p.label" @click="change({ cape: p.id })" />
      </div>
    </fieldset>
    <fieldset v-if="state.caps.variants.length > 1" class="grid gap-2">
      <legend class="mb-2 text-xs text-muted">{{ $t('skins.cosmetics.options.style') }}</legend>
      <div class="flex flex-wrap gap-1.5">
        <UButton v-for="v in state.caps.variants" :key="v.id" size="sm" :color="state.variant?.id === v.id ? 'primary' : 'neutral'" :variant="state.variant?.id === v.id ? 'soft' : 'outline'" :aria-pressed="state.variant?.id === v.id" :label="v.label" @click="change({ variant: v.id })" />
      </div>
    </fieldset>
    <fieldset v-if="paints.length" class="grid gap-2">
      <legend class="mb-2 text-xs text-muted">{{ $t('skins.cosmetics.options.colors') }}</legend>
      <label v-for="c in paints" :key="c.id" class="flex items-center justify-between gap-3 text-[13px]">
        {{ c.label }}
        <span class="flex items-center gap-2">
          <span class="font-mono text-xs text-muted">{{ state.colors[c.id]!.toUpperCase() }}</span>
          <input type="color" class="size-8 cursor-pointer rounded-md border border-default bg-transparent" :value="state.colors[c.id]" @input="change({ color: [c.id, ($event.target as HTMLInputElement).value] })">
        </span>
      </label>
    </fieldset>
    <fieldset v-if="state.caps.outline" class="grid gap-2">
      <legend class="mb-2 text-xs text-muted">{{ $t('skins.cosmetics.options.outline') }}</legend>
      <USwitch :model-value="state.outline" size="sm" :label="$t('skins.cosmetics.options.showOutline')" @update:model-value="change({ outline: $event })" />
      <label v-if="state.outline && outline" class="flex items-center justify-between gap-3 text-[13px]">
        {{ $t('skins.cosmetics.options.outlineColor') }}
        <input type="color" class="size-8 cursor-pointer rounded-md border border-default bg-transparent" :value="state.colors[outline.id]" @input="change({ color: [outline.id, ($event.target as HTMLInputElement).value] })">
      </label>
    </fieldset>
    <fieldset v-if="state.caps.sides.length > 1" class="grid gap-2">
      <legend class="mb-2 text-xs text-muted">{{ $t('skins.cosmetics.options.position') }}</legend>
      <div class="flex flex-wrap gap-1.5">
        <UButton v-for="side in state.caps.sides" :key="side" size="sm" :color="state.side === side ? 'primary' : 'neutral'" :variant="state.side === side ? 'soft' : 'outline'" :aria-pressed="state.side === side" :label="$t(`skins.cosmetics.options.${side}`)" @click="change({ side })" />
      </div>
    </fieldset>
    <fieldset v-if="state.caps.height" class="grid gap-2">
      <legend class="mb-2 text-xs text-muted">
        {{ $t('skins.cosmetics.options.height') }}
        <output class="ml-2 text-highlighted tabular-nums">{{ state.height > 0 ? '+' : '' }}{{ state.height }} px</output>
      </legend>
      <USlider :model-value="state.height" :min="DECORATION_HEIGHT.min" :max="DECORATION_HEIGHT.max" :step="DECORATION_HEIGHT.step" size="sm" :aria-label="$t('skins.cosmetics.options.height')" @update:model-value="change({ height: Number($event) })" />
    </fieldset>

    <p v-if="error" role="alert" class="text-[13px] text-error">{{ error }}</p>
    <div class="flex flex-wrap items-center gap-2">
      <UButton v-if="Object.keys(draft).length" size="sm" color="neutral" variant="ghost" icon="i-lucide-rotate-ccw" :label="$t('skins.cosmetics.options.reset')" @click="set({})" />
      <span class="flex-1" />
      <UButton size="sm" color="neutral" variant="ghost" :disabled="saving" :label="$t('common.cancel')" @click="emit('close')" />
      <UButton size="sm" :loading="saving" :disabled="!changed" :label="$t('skins.cosmetics.options.save')" @click="emit('save', draft)" />
    </div>
  </div>
</template>

<script setup lang="ts">
const props = defineProps<{ item: WardrobeItem, saved?: DecorationSettings, saving: boolean, error?: string }>()
const emit = defineEmits<{ preview: [settings: DecorationSettings], save: [settings: DecorationSettings], close: [] }>()

const draft = shallowRef<DecorationSettings>(cleanSettings(props.item, props.saved))
const state = computed(() => resolveSettings(props.item, draft.value))
const paints = computed(() => state.value.caps.colors.filter(c => c.layer !== 'outline'))
const outline = computed(() => state.value.caps.colors.find(c => c.layer === 'outline'))
const presets = computed(() => props.item.slot === 'cloak' ? props.item.cape?.presets ?? [] : [])
const changed = computed(() => JSON.stringify(draft.value) !== JSON.stringify(cleanSettings(props.item, props.saved)))

function set(value: DecorationSettings) {
  draft.value = cleanSettings(props.item, value)
  emit('preview', draft.value)
}

function change(patch: { color?: [string, string], variant?: string, outline?: boolean, side?: DecorationSide, height?: number, cape?: string }) {
  const s = state.value
  set({
    colors: { ...s.colors, ...(patch.color ? { [patch.color[0]]: patch.color[1] } : {}) },
    outline: patch.outline ?? s.outline,
    variant: patch.variant ?? s.variant?.id,
    side: patch.side ?? s.side,
    height: patch.height ?? s.height,
    cape: patch.cape ?? s.cape,
  })
}
</script>
