<template>
  <UButton icon="i-lucide-folder-input" color="neutral" variant="soft" size="sm" :loading="checking" :label="$t('settings.launcher.move.button')" @click="pick" />

  <UModal v-model:open="isOpen" :dismissible="!busy" :close="!busy" :title="$t('settings.launcher.move.title')" :ui="{ content: 'max-w-lg' }">
    <template #body>
      <div v-if="target" class="space-y-3 text-sm">
        <p class="break-all font-mono text-xs text-highlighted">{{ target.path }}</p>
        <UAlert v-if="problem" color="error" variant="subtle" icon="i-lucide-circle-alert" :description="problem" />
        <p v-else-if="target.used" class="text-muted">{{ $t('settings.launcher.move.used') }}</p>
        <template v-else>
          <p class="text-muted">{{ $t(target.same_disk ? 'settings.launcher.move.sameDisk' : 'settings.launcher.move.copy', { size: fileSize(target.bytes) }) }}</p>
          <p class="text-muted">{{ $t('settings.launcher.move.safe') }}</p>
        </template>
        <div v-if="moving" role="status">
          <UProgress size="sm" :model-value="done" :max="target.bytes || 1" :aria-label="$t('settings.launcher.move.title')" />
          <p class="mt-1.5 text-[13px] tabular-nums text-muted">{{ fileSize(done) }} / {{ fileSize(target.bytes) }}</p>
        </div>
        <UAlert v-if="error" color="error" variant="subtle" icon="i-lucide-circle-alert" :description="error" />
      </div>
    </template>
    <template #footer>
      <div class="flex w-full justify-end gap-2">
        <UButton color="neutral" variant="ghost" :label="$t('common.cancel')" :disabled="busy && !moving" @click="cancel" />
        <UButton v-if="!problem" :loading="busy" :label="$t(target?.used ? 'settings.launcher.move.use' : 'settings.launcher.move.start')" @click="start" />
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
import { Channel, invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'

interface Target { path: string, problem: 'inside' | 'onedrive' | 'taken' | null, used: boolean, bytes: number, free: number | null, same_disk: boolean }

const { t } = useI18n()
const toast = useToast()
const isOpen = ref(false)
const checking = ref(false)
const busy = ref(false)
const moving = computed(() => busy.value && !target.value?.used)
const target = ref<Target | null>(null)
const done = ref(0)
const error = ref('')

const problem = computed(() => {
  const to = target.value
  if (!to) return ''
  if (to.problem) return t(`settings.launcher.move.problem.${to.problem}`)
  if (!to.used && !to.same_disk && to.free !== null && to.free < to.bytes) return t('settings.launcher.move.problem.space', { size: fileSize(to.bytes), free: fileSize(to.free) })
  return ''
})

async function pick() {
  const folder = await open({ directory: true, multiple: false })
  if (typeof folder !== 'string') return
  checking.value = true
  try {
    target.value = await invoke<Target>('check_data_folder', { folder })
    done.value = 0
    error.value = ''
    isOpen.value = true
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    checking.value = false
  }
}

async function start() {
  if (!target.value) return
  busy.value = true
  error.value = ''
  const progress = new Channel<{ bytes: number }>()
  progress.onmessage = (p) => { done.value = p.bytes }
  try {
    // The launcher starts again when either of these works.
    if (target.value.used) await invoke('use_data_folder', { folder: target.value.path })
    else await invoke('move_data_folder', { folder: target.value.path, progress })
  } catch (e) {
    busy.value = false
    if (errorCode(e) === 'cancelled') isOpen.value = false
    else error.value = errorText(e)
  }
}

function cancel() {
  if (moving.value) invoke('cancel_data_move')
  else isOpen.value = false
}
</script>
