<template>
  <UModal v-model:open="open" :title="$t('packVersion.title')" :ui="{ content: 'max-w-xl' }">
    <template #body>
      <div v-if="loading" class="py-8 text-center text-sm text-muted">{{ $t('common.loading') }}</div>
      <p v-else-if="error" class="text-sm text-error">{{ error }}</p>
      <div v-else-if="!versions.length" class="py-8 text-center text-sm text-muted">{{ $t('modrinth.noVersions') }}</div>
      <div v-else-if="chosen" class="rounded-lg border border-warning/40 bg-warning/10 p-3 text-sm" role="alert">
        <p class="font-medium text-warning">{{ $t('packVersion.otherGame', { to: gameOf(chosen), from: instance.mc_version }) }}</p>
        <p class="mt-1 text-toned">{{ $t('packVersion.otherGameHint') }}</p>
      </div>
      <ul v-else class="max-h-[55vh] space-y-1.5 overflow-y-auto">
        <li v-for="v in versions" :key="v.id" class="flex items-center gap-3 rounded-lg border border-default bg-muted p-2.5">
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-2">
              <span class="truncate text-sm font-medium" :title="v.name">{{ v.version_number || v.name }}</span>
              <UBadge v-if="v.id === instance.modpack_version_id" color="success" variant="subtle" size="xs" :label="$t('changeLoader.current')" />
              <UBadge v-else-if="v.version_type !== 'release'" color="warning" variant="subtle" size="xs" :label="v.version_type" />
            </div>
            <div class="mt-0.5 truncate text-xs tabular-nums text-muted">
              Minecraft {{ gameOf(v) }}<template v-if="v.loaders.length"> · {{ v.loaders.join(', ') }}</template> · {{ new Date(v.date_published).toLocaleDateString() }}
            </div>
          </div>
          <UButton size="xs" color="neutral" variant="soft" :disabled="v.id === instance.modpack_version_id" :label="$t('mods.useVersion')" @click="pick(v)" />
        </li>
      </ul>
    </template>
    <template #footer>
      <div v-if="chosen" class="flex w-full justify-end gap-2">
        <UButton variant="ghost" color="neutral" :label="$t('common.cancel')" @click="chosen = null" />
        <UButton color="warning" :label="$t('mods.changeVersion')" @click="use(chosen)" />
      </div>
      <ModalHint v-else>{{ $t('instance.packUpdateHint') }}</ModalHint>
    </template>
  </UModal>
</template>

<script setup lang="ts">
import type { Instance } from '~/types/launcher'
import type { ModrinthVersion } from '~/types/modrinth'

const props = defineProps<{ instance: Instance }>()
const emit = defineEmits<{ pick: [versionId: string] }>()
const open = defineModel<boolean>('open', { required: true })
const modrinth = useModrinth()

const versions = ref<ModrinthVersion[]>([])
const loading = ref(false)
const error = ref('')
/** A version for another Minecraft, waiting for the player to agree. */
const chosen = ref<ModrinthVersion | null>(null)

const gameOf = (v: ModrinthVersion) => v.game_versions.join(', ')

watch(open, async (now) => {
  if (!now) return
  chosen.value = null
  error.value = ''
  versions.value = []
  loading.value = true
  try {
    versions.value = await modrinth.modpackVersions(props.instance.id)
  } catch (e) {
    error.value = errorText(e)
  } finally {
    loading.value = false
  }
})

function pick(v: ModrinthVersion) {
  if (v.game_versions.includes(props.instance.mc_version)) use(v)
  else chosen.value = v
}

function use(v: ModrinthVersion) {
  open.value = false
  emit('pick', v.id)
}
</script>
