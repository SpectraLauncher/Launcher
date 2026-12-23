<template>
  <details v-if="fold" class="group mt-7" :open="opened">
    <summary class="flex cursor-pointer list-none items-center gap-2 rounded-md text-[15px] font-semibold text-highlighted focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-primary [&::-webkit-details-marker]:hidden">
      <h2>{{ title }}</h2>
      <UIcon name="i-lucide-chevron-down" class="size-4 text-muted transition-transform group-open:rotate-180 motion-reduce:transition-none" />
    </summary>
    <div class="mt-2 space-y-1.5">
      <slot />
    </div>
  </details>
  <section v-else class="mt-7 first:mt-0">
    <div class="mb-2 flex items-center gap-2">
      <h2 class="flex-1 text-[15px] font-semibold text-highlighted">{{ title }}</h2>
      <slot name="actions" />
    </div>
    <div class="space-y-1.5">
      <slot />
    </div>
  </section>
</template>

<script setup lang="ts">
import type { Settings } from '~/types/launcher'

const props = defineProps<{
  title: string
  /** Folds the group away, unless one of these settings is changed. */
  fold?: (keyof Settings)[]
}>()
const opened = !!props.fold && useSettings().isChanged(...props.fold)
</script>
