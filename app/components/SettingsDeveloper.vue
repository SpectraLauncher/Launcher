<template>
  <template v-if="s">
    <SettingsGroup v-if="addons.available" :title="$t('settings.sections.addons')">
      <SettingsRow id="addon_dev_mode" :keys="['addon_dev_mode']">
        <USwitch v-model="s.addon_dev_mode" :aria-label="$t(SETTINGS.addon_dev_mode.title)" />
      </SettingsRow>
    </SettingsGroup>

    <SettingsGroup :title="$t('settings.heads.devTools')">
      <SettingsRow id="debug_log" :keys="['debug_log']">
        <USwitch v-model="s.debug_log" :aria-label="$t(SETTINGS.debug_log.title)" />
      </SettingsRow>
      <SettingsRow id="console">
        <UButton trailing-icon="i-lucide-square-arrow-out-up-right" color="neutral" variant="soft" size="sm" :label="$t('settings.open')" @click="run(() => invoke('open_console_window', { id: null }))" />
      </SettingsRow>
      <SettingsRow id="logs_folder">
        <UButton icon="i-lucide-folder-open" color="neutral" variant="soft" size="sm" :label="$t('settings.open')" @click="run(() => invoke('open_storage_folder', { key: 'logs' }))" />
      </SettingsRow>
    </SettingsGroup>
  </template>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'

const { settings: s, save } = useSettings()
const addons = useAddonsStore()
const toast = useToast()

// Loading an addon from a folder asks for the saved setting right away.
watch(() => s.value?.addon_dev_mode, (_, before) => { if (before !== undefined) save() })

async function run(fn: () => Promise<unknown>) {
  try {
    await fn()
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}
</script>
