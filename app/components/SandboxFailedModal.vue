<template>
  <UModal :open="!!failed" :title="$t('sandbox.failedTitle')" :ui="{ content: 'max-w-lg' }" @update:open="(open: boolean) => { if (!open) failed = null }">
    <template #body>
      <div class="space-y-3 text-sm">
        <p>{{ $t('sandbox.failedDesc', { name }) }}</p>
        <p class="text-muted">{{ $t('sandbox.failedWarning') }}</p>
        <p class="break-words font-mono text-xs text-muted">{{ failed?.detail }}</p>
      </div>
    </template>
    <template #footer>
      <div class="flex w-full flex-wrap justify-end gap-2">
        <UButton color="warning" variant="soft" :label="$t('sandbox.startWithout')" @click="again(true)" />
        <UButton :label="$t('sandbox.retry')" @click="again(false)" />
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
const mc = useMinecraftLaunch()
const failed = mc.sandboxFailed
const instances = useInstancesStore()
const name = computed(() => instances.instances.find(i => i.id === failed.value?.id)?.name ?? 'Minecraft')

function again(withoutSandbox: boolean) {
  const launch = failed.value
  failed.value = null
  // A new failure opens this window again or shows on the instance's page.
  if (launch) mc.launch(launch.id, launch.quickPlay, withoutSandbox).catch(() => {})
}
</script>
