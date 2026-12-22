<script setup lang="ts">
import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { openExternal } from '~/utils/openExternal'

interface PackWarning {
  id: string
  whole_pack: boolean
  files: Array<{ path: string, title: string, description: string | null, url: string }>
}

const { t } = useI18n()
const toast = useToast()
const warnings = ref<PackWarning[]>([])
const warning = computed(() => warnings.value[0])
const submitting = ref(false)
const listeners: UnlistenFn[] = []
let disposed = false

onMounted(async () => {
  if (!isTauri()) return
  listeners.push(...await Promise.all([
    listen<PackWarning>('modgrade://pack-warning', ({ payload }) => {
      warnings.value.push(payload)
    }),
    listen<'unavailable' | 'incomplete'>('modgrade://pack-check', ({ payload }) => {
      toast.add({ id: `modgrade-${payload}`, title: t(`modgradePack.${payload}`), color: 'warning' })
    }),
  ]))
  if (disposed) listeners.forEach(unlisten => unlisten())
})

onBeforeUnmount(() => {
  disposed = true
  listeners.forEach(unlisten => unlisten())
})

async function decide(remove: boolean) {
  if (!warning.value || submitting.value) return
  submitting.value = true
  try {
    await invoke('modgrade_pack_decision', { id: warning.value.id, remove })
  } catch {
    toast.add({ title: t('modgradePack.expired'), color: 'error' })
  } finally {
    warnings.value.shift()
    submitting.value = false
  }
}

async function showReport(url: string) {
  try {
    await openExternal(url)
  } catch {
    toast.add({ title: t('modgradePack.reportUnavailable'), color: 'error' })
  }
}
</script>

<template>
  <UModal
    :open="Boolean(warning)"
    :close="false"
    :dismissible="false"
    :title="t('modgradePack.title')"
    :description="t(warning?.whole_pack ? 'modgradePack.wholePack' : 'modgradePack.files')"
    :ui="{ content: 'sm:max-w-lg', footer: 'flex flex-wrap justify-end' }"
  >
    <template #title>
      <span class="flex items-center gap-2">
        <UIcon name="i-lucide-shield-alert" class="size-5 shrink-0 text-warning" />
        {{ t('modgradePack.title') }}
      </span>
    </template>
    <template #body>
      <ul class="max-h-[45dvh] space-y-3 overflow-y-auto">
        <li v-for="(file, index) in warning?.files" :key="index" class="rounded-lg bg-elevated p-3 ring ring-default">
          <p class="break-all font-mono text-xs font-medium text-highlighted">{{ file.path }}</p>
          <p class="mt-2 break-words text-sm font-medium">{{ file.title }}</p>
          <p v-if="file.description" class="mt-1 break-words text-sm text-muted">{{ file.description }}</p>
          <UButton
            class="-ml-2 mt-1"
            color="warning"
            variant="ghost"
            size="sm"
            trailing-icon="i-lucide-external-link"
            :label="t('modgradePack.report')"
            @click="showReport(file.url)"
          />
        </li>
      </ul>
    </template>
    <template #footer>
      <UButton
        color="neutral"
        variant="outline"
        :label="t('modgradePack.ignore')"
        :disabled="submitting"
        @click="decide(false)"
      />
      <UButton
        autofocus
        color="warning"
        :icon="warning?.whole_pack ? 'i-lucide-x' : 'i-lucide-trash-2'"
        :label="t(warning?.whole_pack ? 'modgradePack.cancel' : 'modgradePack.remove')"
        :disabled="submitting"
        @click="decide(true)"
      />
    </template>
  </UModal>
</template>
