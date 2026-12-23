<template>
  <template v-if="s">
    <SettingsGroup :title="$t('settings.heads.game')">
      <SettingsRow id="default_memory_mb" :keys="['default_memory_mb']">
        <USelect :model-value="preset" :items="presets" class="w-28" :placeholder="$t('settings.game.custom')" :aria-label="$t('settings.game.presets')" @update:model-value="(mb: number) => { s!.default_memory_mb = mb }" />
        <UInput :model-value="s.default_memory_mb" type="number" :min="memory.minMb" :max="memory.maxMb.value" step="256" class="w-28" :ui="{ base: 'tabular-nums' }" :aria-label="$t('settings.defaults.memory')" @change="setMemory">
          <template #trailing><span class="text-[13px] text-muted">MB</span></template>
        </UInput>
      </SettingsRow>
      <SettingsRow id="default_fullscreen" :keys="['default_fullscreen']">
        <USwitch v-model="s.default_fullscreen" :aria-label="$t(SETTINGS.default_fullscreen.title)" />
      </SettingsRow>
      <SettingsRow id="resolution" :keys="['default_width', 'default_height']">
        <UInput v-model="width" type="number" min="1" placeholder="854" class="w-22" :ui="{ base: 'tabular-nums' }" :aria-label="$t('instSettings.width')" />
        <span class="text-muted" aria-hidden="true">×</span>
        <UInput v-model="height" type="number" min="1" placeholder="480" class="w-22" :ui="{ base: 'tabular-nums' }" :aria-label="$t('instSettings.height')" />
      </SettingsRow>
      <SettingsRow v-if="platform === 'windows'" id="remember_game_window" :keys="['remember_game_window']">
        <USwitch v-model="s.remember_game_window" :aria-label="$t(SETTINGS.remember_game_window.title)" />
      </SettingsRow>
      <SettingsRow id="cosmetics_enabled" :keys="['cosmetics_enabled']">
        <USwitch v-model="s.cosmetics_enabled" :aria-label="$t(SETTINGS.cosmetics_enabled.title)" />
      </SettingsRow>
    </SettingsGroup>

    <SettingsGroup :title="$t('sandbox.tab')">
      <SettingsRow id="sandbox" :keys="['sandbox']" beta>
        <USwitch v-model="s.sandbox.enabled" :aria-label="$t(SETTINGS.sandbox.title)" />
        <template v-if="s.sandbox.enabled" #below>
          <SandboxOptions v-model="s.sandbox" />
        </template>
      </SettingsRow>
    </SettingsGroup>

    <SettingsGroup :title="$t('settings.heads.content')">
      <SettingsRow id="snapshot_before_updates" :keys="['snapshot_before_updates']">
        <USwitch v-model="s.snapshot_before_updates" :aria-label="$t(SETTINGS.snapshot_before_updates.title)" />
      </SettingsRow>
      <SettingsRow id="snapshot_keep" :keys="['snapshot_keep']">
        <UInputNumber v-model="s.snapshot_keep" :min="1" :max="50" class="w-28" :disabled="!s.snapshot_before_updates" :aria-label="$t(SETTINGS.snapshot_keep.title)" />
      </SettingsRow>
      <SettingsRow id="template">
        <UButton icon="i-lucide-folder-open" color="neutral" variant="soft" size="sm" :label="$t('settings.open')" @click="openTemplate" />
      </SettingsRow>
    </SettingsGroup>

    <SettingsGroup :title="$t('settings.heads.advanced')" :fold="[...ADVANCED]">
      <SettingsRow id="default_java_args" :keys="['default_java_args']">
        <UInput v-model="javaArgs" placeholder="-XX:+UseG1GC" class="w-72" :ui="{ base: 'font-mono text-xs' }" :aria-label="$t(SETTINGS.default_java_args.title)" />
      </SettingsRow>
      <SettingsRow id="default_game_args" :keys="['default_game_args']">
        <UInput v-model="gameArgs" placeholder="--demo" class="w-72" :ui="{ base: 'font-mono text-xs' }" :aria-label="$t(SETTINGS.default_game_args.title)" />
      </SettingsRow>
      <SettingsRow id="default_env_vars" :keys="['default_env_vars']">
        <UButton icon="i-lucide-plus" size="sm" color="neutral" variant="soft" :label="$t('instSettings.addEnv')" @click="() => { s!.default_env_vars.push({ key: '', value: '' }) }" />
        <template v-if="s.default_env_vars.length" #below>
          <div class="space-y-2">
            <div v-for="(e, i) in s.default_env_vars" :key="i" class="flex gap-2">
              <UInput v-model="e.key" placeholder="KEY" class="flex-1" :ui="{ base: 'font-mono text-xs' }" :aria-label="$t('settings.game.envKey')" />
              <UInput v-model="e.value" placeholder="value" class="flex-1" :ui="{ base: 'font-mono text-xs' }" :aria-label="$t('settings.game.envValue')" />
              <UButton icon="i-lucide-x" color="neutral" variant="ghost" square :aria-label="$t('common.remove')" :title="$t('common.remove')" @click="() => { s!.default_env_vars.splice(i, 1) }" />
            </div>
          </div>
        </template>
      </SettingsRow>
      <SettingsRow id="default_pre_launch" :keys="['default_pre_launch']">
        <UInput v-model="s.default_pre_launch" class="w-72" :ui="{ base: 'font-mono text-xs' }" :aria-label="$t(SETTINGS.default_pre_launch.title)" />
      </SettingsRow>
      <SettingsRow id="default_wrapper" :keys="['default_wrapper']">
        <UInput v-model="s.default_wrapper" placeholder="gamescope" class="w-72" :ui="{ base: 'font-mono text-xs' }" :aria-label="$t(SETTINGS.default_wrapper.title)" />
      </SettingsRow>
      <SettingsRow id="default_post_exit" :keys="['default_post_exit']">
        <UInput v-model="s.default_post_exit" class="w-72" :ui="{ base: 'font-mono text-xs' }" :aria-label="$t(SETTINGS.default_post_exit.title)" />
      </SettingsRow>
    </SettingsGroup>
  </template>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import type { Settings } from '~/types/launcher'

const { settings: s } = useSettings()
const ADVANCED = ['default_java_args', 'default_game_args', 'default_env_vars', 'default_pre_launch', 'default_wrapper', 'default_post_exit'] as const satisfies (keyof Settings)[]
const templateToast = useToast()
const openTemplate = () => invoke('open_storage_folder', { key: 'template' }).catch(e => templateToast.add({ title: errorText(e), color: 'error' }))
const memory = useSystemMemory()
const { platform } = usePlatform()
onMounted(memory.ensure)

const size = (key: 'default_width' | 'default_height') => computed({
  get: () => s.value?.[key] ?? undefined,
  set: (value: number | string | undefined) => {
    const n = Math.round(Number(value))
    // Emptied, or not a size: the game picks its own.
    if (s.value) s.value[key] = n > 0 ? n : undefined
  },
})
const width = size('default_width')
const height = size('default_height')

// Presets up to half of the memory there is, which leaves the system room.
const presets = computed(() => [2, 3, 4, 6, 8, 12, 16, 24, 32]
  .map(gb => gb * 1024)
  .filter(mb => mb <= (memory.totalMb.value ? memory.totalMb.value / 2 : 16384))
  .map(mb => ({ value: mb, label: `${mb / 1024} GB` })))
const preset = computed(() => presets.value.find(p => p.value === s.value?.default_memory_mb)?.value)
function setMemory(e: Event) {
  const input = e.target as HTMLInputElement
  const mb = Math.round(Number(input.value))
  if (!s.value) return
  if (mb > 0) s.value.default_memory_mb = Math.min(Math.max(mb, memory.minMb), memory.maxMb.value)
  input.value = String(s.value.default_memory_mb)
}

const args = (key: 'default_java_args' | 'default_game_args') => {
  // Kept as typed while typing; splitting on every key would eat the spaces.
  const text = ref(s.value?.[key]?.join(' ') ?? '')
  watch(() => s.value?.[key], (list) => {
    if (text.value.split(/\s+/).filter(Boolean).join(' ') !== (list ?? []).join(' ')) text.value = (list ?? []).join(' ')
  })
  watch(text, (value) => { if (s.value) s.value[key] = value.split(/\s+/).filter(Boolean) })
  return text
}
const javaArgs = args('default_java_args')
const gameArgs = args('default_game_args')
</script>
