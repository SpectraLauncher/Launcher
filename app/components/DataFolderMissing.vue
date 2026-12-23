<template>
  <UModal :open="!!missing" :dismissible="false" :close="false" :title="$t('settings.launcher.move.missing')" :description="$t('settings.launcher.move.missingDesc')" :ui="{ content: 'max-w-lg' }">
    <template #body>
      <p class="break-all font-mono text-xs text-highlighted">{{ missing }}</p>
      <p class="mt-3 text-sm text-muted">{{ $t('settings.launcher.move.defaultHint') }}</p>
      <UAlert v-if="error" color="error" variant="subtle" icon="i-lucide-circle-alert" :description="error" class="mt-3" />
    </template>
    <template #footer>
      <!-- The first button has the focus, and that has to be the one that changes nothing. -->
      <div class="flex w-full flex-row-reverse gap-2">
        <UButton icon="i-lucide-refresh-cw" :label="$t('common.retry')" @click="run(relaunch)" />
        <UButton color="neutral" variant="ghost" :label="$t('settings.launcher.move.useDefault')" @click="run(() => invoke('use_data_folder', { folder: null }))" />
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { relaunch } from '@tauri-apps/plugin-process'

const missing = ref<string | null>(null)
const error = ref('')
onMounted(async () => {
  missing.value = (await invoke<{ missing?: string }>('get_launcher_paths').catch(() => null))?.missing ?? null
})

async function run(fn: () => Promise<unknown>) {
  error.value = ''
  try {
    await fn()
  } catch (e) {
    error.value = errorText(e)
  }
}
</script>
