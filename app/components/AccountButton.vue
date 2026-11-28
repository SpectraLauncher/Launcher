<script setup lang="ts">
const panel = useAccountPanel()
</script>

<template>
  <button
    type="button"
    data-account-toggle
    style="-webkit-app-region: no-drag"
    class="flex h-7 items-center gap-1.5 rounded-full border pr-2.5 pl-2 text-xs transition-colors"
    :class="panel.isOpen.value
      ? 'border-primary/50 bg-primary/15 text-highlighted'
      : 'border-default bg-muted text-toned hover:border-(--ui-border-accented) hover:bg-elevated'"
    :aria-expanded="panel.isOpen.value"
    @click="panel.toggle({ kind: 'signIn' })"
  >
    <UIcon name="i-lucide-user-round" class="size-3.5 shrink-0" />
    {{ $t('spectra.signIn') }}
  </button>
</template>
