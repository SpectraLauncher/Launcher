<template>
  <UModal v-model:open="open" :title="$t('mods.updateTitle')" :ui="{ content: 'max-w-2xl' }">
    <template #body>
      <UCheckbox
        class="mb-2 px-2.5"
        :model-value="picked.size === mods.length ? true : picked.size ? 'indeterminate' : false"
        :label="$t('mods.selectAll')"
        @update:model-value="picked = new Set($event === true ? mods.map(m => m.project_id) : [])"
      />
      <div class="max-h-[55vh] space-y-1.5 overflow-y-auto">
        <div v-for="mod in mods" :key="mod.project_id" class="flex items-center gap-3 rounded-lg border border-default bg-muted p-2.5">
          <UCheckbox :model-value="picked.has(mod.project_id)" :aria-label="mod.name" @update:model-value="toggle(mod.project_id, $event === true)" />
          <img v-if="mod.icon" :src="mod.icon" alt="" class="size-8 shrink-0 rounded-md object-cover">
          <UIcon v-else name="i-lucide-blocks" class="size-5 shrink-0 text-dimmed" />
          <div class="min-w-0 flex-1">
            <p class="truncate text-sm font-medium">{{ mod.name }}</p>
            <p class="truncate text-xs text-muted">{{ mod.version ?? '—' }}</p>
          </div>
          <USelectMenu
            :model-value="chosen[mod.project_id] ?? mod.update.version_id"
            :items="versions[mod.project_id] ?? [{ id: mod.update.version_id, label: mod.update.version_number }]"
            value-key="id"
            :loading="loading === mod.project_id"
            :aria-label="`${$t('mods.pickVersion')}: ${mod.name}`"
            class="w-56"
            @update:model-value="chosen[mod.project_id] = $event"
            @update:open="$event && loadVersions(mod)"
          />
        </div>
      </div>
    </template>
    <template #footer>
      <div class="flex w-full items-center gap-3">
        <ModalHint>{{ $t('mods.updateHint') }}</ModalHint>
        <UButton class="ml-auto shrink-0" icon="i-lucide-circle-arrow-up" :disabled="!picked.size" :label="$t('mods.updatePicked', { n: picked.size })" @click="update" />
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
import type { ModUpdate, ModrinthVersion } from '~/types/modrinth'

export interface UpdatableMod { project_id: string, name: string, version: string | null, icon?: string, update: ModUpdate }

const open = defineModel<boolean>('open', { required: true })
const props = defineProps<{ mods: UpdatableMod[], versionsOf: (projectId: string) => Promise<ModrinthVersion[]> }>()
const emit = defineEmits<{ update: [picks: { project_id: string, version_id: string }[]] }>()

const toast = useToast()
const picked = ref(new Set<string>())
const chosen = ref<Record<string, string>>({})
const versions = ref<Record<string, { id: string, label: string }[]>>({})
const loading = ref('')

watch(open, (is) => {
  if (!is) return
  picked.value = new Set(props.mods.map(m => m.project_id))
  chosen.value = {}
  versions.value = {}
}, { immediate: true })

function toggle(id: string, on: boolean) {
  const next = new Set(picked.value)
  if (on) next.add(id)
  else next.delete(id)
  picked.value = next
}

async function loadVersions(mod: UpdatableMod) {
  if (versions.value[mod.project_id]) return
  loading.value = mod.project_id
  try {
    const list = await props.versionsOf(mod.project_id)
    versions.value[mod.project_id] = list.map(v => ({ id: v.id, label: v.version_number || v.name }))
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    loading.value = ''
  }
}

function update() {
  emit('update', props.mods.filter(m => picked.value.has(m.project_id))
    .map(m => ({ project_id: m.project_id, version_id: chosen.value[m.project_id] ?? m.update.version_id })))
  open.value = false
}
</script>
