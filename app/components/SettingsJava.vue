<template>
  <div>
    <SettingsGroup :title="$t('settings.java.installed')">
      <template #actions>
        <UButton icon="i-lucide-folder-open" color="neutral" variant="soft" size="sm" :label="$t('settings.java.launcherFolder')" @click="run(() => invoke('open_storage_folder', { key: 'runtimes' }))" />
        <UButton icon="i-lucide-refresh-cw" color="neutral" variant="soft" size="sm" :loading="java.scanning.value" :label="$t('settings.refresh')" @click="java.scan()" />
      </template>

      <p class="pb-1 text-[13px] text-muted">{{ $t('settings.java.autoHint') }}</p>
      <div id="setting-java_runtimes" class="overflow-hidden rounded-xl border border-default">
        <table class="w-full table-fixed text-left text-[13px]">
          <thead class="bg-muted">
            <tr class="text-[11px] font-medium tracking-wide text-muted uppercase">
              <th class="w-44 px-4 py-2.5 font-medium">{{ $t('settings.java.vendor') }}</th>
              <th class="w-28 px-4 py-2.5 font-medium">{{ $t('settings.java.version') }}</th>
              <th class="px-4 py-2.5 font-medium">{{ $t('settings.java.path') }}</th>
              <th class="w-40 px-4 py-2.5"><span class="sr-only">{{ $t('settings.java.actions') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <template v-if="!java.installations.value.length">
              <template v-if="java.scanning.value">
                <tr v-for="n in 3" :key="n" class="border-t border-default"><td colspan="4" class="px-4 py-3.5"><span class="block h-3 w-1/2 animate-pulse rounded bg-elevated" /></td></tr>
              </template>
              <tr v-else class="border-t border-default"><td colspan="4" class="px-4 py-6 text-center text-muted">{{ $t('settings.java.noJava') }}</td></tr>
            </template>
            <tr v-for="inst in java.installations.value" :key="inst.path" class="border-t border-default transition-colors hover:bg-muted/60">
              <td class="truncate px-4 py-2.5 font-medium text-highlighted">
                {{ inst.vendor || 'Java' }} {{ inst.major ?? '' }}
              </td>
              <td class="truncate px-4 py-2.5 tabular-nums text-default">{{ inst.version }}</td>
              <td class="truncate px-4 py-2.5 font-mono text-xs text-muted" :title="inst.path">{{ inst.path }}</td>
              <td class="px-4 py-1.5">
                <div class="flex items-center justify-end gap-1">
                  <span v-if="settings?.default_java_path === inst.path" class="px-2 text-[13px] text-muted">{{ $t('settings.java.isDefault') }}</span>
                  <UButton v-else-if="settings" icon="i-lucide-star" size="sm" color="neutral" variant="ghost" square :aria-label="`${$t('settings.java.setDefault')}: ${inst.path}`" :title="$t('settings.java.setDefault')" @click="setDefault(inst.path)" />
                  <template v-if="isOurs(inst.path)">
                    <UButton
                      icon="i-lucide-trash-2"
                      size="sm"
                      color="neutral"
                      variant="ghost"
                      class="hover:text-error"
                      :class="{ 'text-error': confirming === inst.path }"
                      :label="confirming === inst.path ? $t('settings.java.removeConfirm') : undefined"
                      :loading="removing === inst.path"
                      :aria-label="`${$t('settings.java.remove')}: ${inst.path}`"
                      :title="$t('settings.java.remove')"
                      @click="remove(inst.path)"
                      @blur="confirming = ''"
                    />
                  </template>
                  <span v-else class="px-2 text-[13px] text-dimmed">{{ $t('settings.java.system') }}</span>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </SettingsGroup>

    <div v-if="settings" class="mt-4">
      <SettingsRow id="default_java_path" :keys="['default_java_path']" wip>
        <template #below>
          <div class="flex gap-2">
            <UInput v-model="settings.default_java_path" placeholder="javaw.exe" class="flex-1" :ui="{ base: 'font-mono text-xs' }" :aria-label="$t('settings.java.defaultPath')" />
            <UButton icon="i-lucide-folder" color="neutral" variant="soft" :label="$t('settings.browse')" @click="browse" />
          </div>
          <p v-if="pathError" role="alert" class="mt-2 text-[13px] text-error">{{ pathError }}</p>
        </template>
      </SettingsRow>
    </div>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'

const { t } = useI18n()
const { settings } = useSettings()
const java = useJava()
const toast = useToast()

const runtimes = ref('')
onMounted(async () => {
  java.scan()
  runtimes.value = (await invoke<{ runtimes: string }>('get_launcher_paths').catch(() => null))?.runtimes ?? ''
})

const flat = (path: string) => path.replaceAll('\\', '/').toLowerCase()
const isOurs = (path: string) => !!runtimes.value && flat(path).startsWith(`${flat(runtimes.value)}/`)

async function run(fn: () => Promise<unknown>) {
  try {
    await fn()
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

const confirming = ref('')
const removing = ref('')
async function remove(path: string) {
  if (confirming.value !== path) {
    confirming.value = path
    return
  }
  confirming.value = ''
  removing.value = path
  await run(() => invoke('remove_java_runtime', { path }))
  removing.value = ''
  await java.scan()
}

function setDefault(path: string) {
  if (settings.value) settings.value.default_java_path = path
}

const pathError = ref('')
async function browse() {
  const picked = await open({ multiple: false, directory: false })
  if (typeof picked !== 'string' || !settings.value) return
  pathError.value = ''
  const check = await java.validate(picked).catch(() => null)
  if (check && !check.is_valid) {
    pathError.value = t('settings.java.notJava')
    return
  }
  settings.value.default_java_path = picked
}
</script>
