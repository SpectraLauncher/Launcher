<template>
  <template v-if="s">
    <SettingsGroup :title="$t('settings.heads.general')">
      <SettingsRow id="start_maximized" :keys="['start_maximized']">
        <USwitch v-model="s.start_maximized" :aria-label="$t(SETTINGS.start_maximized.title)" />
      </SettingsRow>
      <SettingsRow id="while_playing" :keys="['while_playing']">
        <USelect v-model="s.while_playing" :items="playing" class="w-52" :aria-label="$t(SETTINGS.while_playing.title)" />
      </SettingsRow>
      <SettingsRow id="open_console_on_launch" :keys="['open_console_on_launch']">
        <USwitch v-model="s.open_console_on_launch" :aria-label="$t(SETTINGS.open_console_on_launch.title)" />
      </SettingsRow>
      <SettingsRow id="close_to_background" :keys="['close_to_background']">
        <USelect v-model="closing" :items="closed" class="w-52" :aria-label="$t(SETTINGS.close_to_background.title)" />
      </SettingsRow>
      <SettingsRow id="tray_icon" :keys="['tray_icon']">
        <!-- Running in the background needs the icon, so it cannot be off then. -->
        <USwitch
          :model-value="s.tray_icon || s.close_to_background"
          :disabled="s.close_to_background"
          :aria-label="$t(SETTINGS.tray_icon.title)"
          @update:model-value="(on: boolean) => { s!.tray_icon = on }"
        />
      </SettingsRow>
      <SettingsRow id="update_channel" :keys="['update_channel']">
        <USelect v-model="s.update_channel" :items="channels" class="w-52" :aria-label="$t(SETTINGS.update_channel.title)" />
      </SettingsRow>
    </SettingsGroup>

    <SettingsGroup :title="$t('settings.heads.privacy')">
      <SettingsRow v-for="key in SWITCHES" :id="key" :key="key" :keys="[key]">
        <USwitch v-model="s[key]" :aria-label="$t(SETTINGS[key].title)" />
      </SettingsRow>
      <SettingsRow v-if="sponsor.sponsors.length" id="sponsor">
        <USwitch
          :model-value="!sponsor.dismissed.value"
          :aria-label="$t(SETTINGS.sponsor.title)"
          @update:model-value="(on: boolean) => { on ? sponsor.restore() : sponsor.dismiss() }"
        />
      </SettingsRow>
      <SettingsRow id="terms">
        <UButton color="neutral" variant="soft" size="sm" trailing-icon="i-lucide-arrow-up-right" :label="$t('settings.launcher.termsOpen')" @click="run(() => openExternal(`${SPECTRA_SITE}/terms`))" />
        <UButton color="neutral" variant="soft" size="sm" trailing-icon="i-lucide-arrow-up-right" :label="$t('settings.launcher.privacyOpen')" @click="run(() => openExternal(`${SPECTRA_SITE}/privacy`))" />
      </SettingsRow>
    </SettingsGroup>

    <SettingsGroup :title="$t('settings.heads.folders')">
      <SettingsRow id="folder">
        <template #desc>
          <p class="mt-0.5 truncate font-mono text-xs text-muted" :title="folder">{{ folder }}</p>
        </template>
        <UButton icon="i-lucide-folder-open" color="neutral" variant="soft" size="sm" :label="$t('settings.open')" @click="run(() => invoke('open_storage_folder', { key: 'root' }))" />
        <DataFolderMove v-if="movable" />
        <template v-if="inOnedrive" #below>
          <p class="text-[13px] text-warning">{{ $t('settings.launcher.onedrive') }}</p>
        </template>
      </SettingsRow>
    </SettingsGroup>
  </template>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'

const SWITCHES = ['discord_rpc', 'track_playtime', 'share_activity', 'crash_reports', 'anonymous_stats'] as const

const { t } = useI18n()
const { settings: s, save } = useSettings()
const inOnedrive = ref(false)
invoke<boolean>('in_onedrive').then(v => (inOnedrive.value = v)).catch(() => {})
const sponsor = useSponsor()
const telemetry = useTelemetry()
const updateTray = useTray()
const updater = useAutoUpdate()
const toast = useToast()

const playing = computed(() => (['keep', 'minimize', 'hide'] as const).map(value => ({ value, label: t(`settings.launcher.playing.${value}`) })))
const closed = computed(() => (['quit', 'background'] as const).map(value => ({ value, label: t(`settings.launcher.closed.${value}`) })))
const channels = computed(() => (['stable', 'ultraviolet'] as const).map(value => ({ value, label: t(`settings.launcher.channels.${value}`) })))
const closing = computed({
  get: () => (s.value?.close_to_background ? 'background' : 'quit'),
  set: (value: string) => { if (s.value) s.value.close_to_background = value === 'background' },
})

// The tray reads the saved file, so that has to be written first.
watch(() => [s.value?.tray_icon, s.value?.close_to_background], async (_, before) => {
  if (before[0] === undefined) return
  await save()
  await updateTray()
})
// The check reads the channel from the saved file too.
watch(() => s.value?.update_channel, async (_, before) => {
  if (before === undefined) return
  await save()
  await updater.checkForUpdates(true)
})
watch(() => s.value?.anonymous_stats, (on, before) => {
  if (on !== undefined && before !== undefined) telemetry.setEnabled(on)
})

const folder = ref('')
const movable = ref(false)
onMounted(async () => {
  const paths = await invoke<{ data_root: string, fixed?: boolean }>('get_launcher_paths').catch(() => null)
  folder.value = paths?.data_root ?? ''
  movable.value = !!paths && !paths.fixed
})

async function run(fn: () => Promise<unknown>) {
  try {
    await fn()
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}
</script>
