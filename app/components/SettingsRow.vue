<template>
  <div
    :id="`setting-${id}`"
    class="rounded-xl bg-muted px-4 py-3 transition-colors duration-500"
    :class="found === id ? 'bg-primary/15 duration-0' : ''"
  >
    <div class="flex min-h-9 items-center gap-4">
      <UIcon :name="info.icon" class="size-5 shrink-0 text-muted" />
      <div class="min-w-0 flex-1">
        <p class="flex items-center gap-2 text-sm font-medium text-highlighted">
          <span>{{ title ?? $t(info.title) }}</span>
          <UBadge v-if="wip" color="neutral" variant="subtle" size="sm" :label="$t('settings.notYet')" />
        </p>
        <slot name="desc">
          <p v-if="info.desc" class="mt-0.5 max-w-[75ch] text-[13px] text-muted">{{ $t(info.desc) }}</p>
        </slot>
      </div>
      <div class="flex shrink-0 items-center gap-2">
        <slot />
        <UButton
          v-if="keys"
          icon="i-lucide-rotate-ccw"
          color="neutral"
          variant="ghost"
          size="sm"
          square
          class="disabled:opacity-25"
          :disabled="!changed"
          :aria-label="`${$t('settings.reset')}: ${title ?? $t(info.title)}`"
          :title="$t('settings.reset')"
          @click="settings.reset(...keys)"
        />
      </div>
    </div>
    <div v-if="$slots.below" class="mt-3 pl-9">
      <slot name="below" />
    </div>
  </div>
</template>

<script setup lang="ts">
import type { Settings } from '~/types/launcher'

const props = defineProps<{
  id: SettingId
  title?: string
  /** The settings this row owns, which the reset button puts back. */
  keys?: (keyof Settings)[]
  /** Saved, but nothing acts on it yet. */
  wip?: boolean
}>()

const settings = useSettings()
const found = useState<string>('settings-found', () => '')

const info = computed(() => SETTINGS[props.id] as { icon: string, title: string, desc?: string })
const changed = computed(() => !!props.keys && settings.isChanged(...props.keys))
</script>
