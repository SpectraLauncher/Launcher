<template>
  <div class="space-y-4">
    <div class="flex items-center justify-between gap-4">
      <div>
        <p class="text-sm font-medium">{{ $t('sandbox.network') }}</p>
        <p class="text-xs text-muted">{{ $t('sandbox.networkDesc') }}</p>
      </div>
      <USwitch v-model="sandbox.network" :aria-label="$t('sandbox.network')" />
    </div>
    <div>
      <p class="text-sm font-medium">{{ $t('sandbox.folders') }}</p>
      <p class="text-xs text-muted">{{ $t('sandbox.foldersDesc') }}</p>
      <div role="group" :aria-label="$t('sandbox.folders')" class="mt-2 flex flex-wrap gap-2">
        <UButton
          v-for="folder in choices"
          :key="folder.path"
          size="sm"
          :icon="isOpen(folder.path) ? 'i-lucide-folder-check' : 'i-lucide-folder'"
          :color="isOpen(folder.path) ? 'primary' : 'neutral'"
          :variant="isOpen(folder.path) ? 'soft' : 'outline'"
          :aria-pressed="isOpen(folder.path)"
          :label="folder.label"
          :title="folder.path"
          class="max-w-60"
          @click="toggle(folder.path)"
        />
        <UButton icon="i-lucide-plus" size="sm" color="neutral" variant="ghost" :label="$t('sandbox.addFolder')" @click="addFolder" />
      </div>
      <p v-if="platform === 'windows' && documents && isOpen(documents)" class="mt-2 text-xs text-muted">{{ $t('sandbox.documentsReadOnly') }}</p>
    </div>
    <p v-if="platform !== 'macos'" class="text-xs text-muted">{{ $t(platform === 'windows' ? 'sandbox.noteWindows' : 'sandbox.noteLinux') }}</p>
  </div>
</template>

<script setup lang="ts">
import { documentDir, downloadDir } from '@tauri-apps/api/path'
import { open } from '@tauri-apps/plugin-dialog'
import type { Sandbox } from '~/types/launcher'

const sandbox = defineModel<Sandbox>({ required: true })
const { platform } = usePlatform()
const { t } = useI18n()

// Some systems do not have these folders.
const documents = ref('')
const downloads = ref('')
documentDir().then((path) => { documents.value = path }, () => {})
downloadDir().then((path) => { downloads.value = path }, () => {})

/** Added folders that were turned off stay here to be turned on again, until the settings close. */
const turnedOff = ref<string[]>([])

const choices = computed(() => {
  const common = [
    { path: documents.value, label: t('sandbox.documents') },
    { path: downloads.value, label: t('sandbox.downloads') },
  ].filter(folder => folder.path)
  const added = new Set([...sandbox.value.folders, ...turnedOff.value].sort())
  for (const { path } of common) added.delete(path)
  return [...common, ...[...added].map(path => ({ path, label: path.split(/[\\/]/).filter(Boolean).pop() ?? path }))]
})

const isOpen = (path: string) => sandbox.value.folders.includes(path)

function toggle(path: string) {
  if (!isOpen(path)) return sandbox.value.folders.push(path)
  sandbox.value.folders.splice(sandbox.value.folders.indexOf(path), 1)
  turnedOff.value.push(path)
}

async function addFolder() {
  const path = await open({ multiple: false, directory: true })
  if (typeof path === 'string' && !isOpen(path)) toggle(path)
}
</script>
