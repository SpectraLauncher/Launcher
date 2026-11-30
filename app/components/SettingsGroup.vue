<template>
  <section class="mt-7 first:mt-0">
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
defineProps<{ title: string }>()
</script>
