<template>
  <div class="mt-1 max-w-sm rounded-xl border border-default bg-elevated/60 p-3">
    <div class="flex items-center gap-3">
      <InstanceIcon v-if="local" :instance="local" class="size-10 shrink-0 rounded-lg" />
      <span v-else class="flex size-10 shrink-0 items-center justify-center rounded-lg bg-accented font-semibold text-highlighted">{{ instanceInitial({ name: share.name }) }}</span>
      <div class="min-w-0 flex-1">
        <p class="truncate text-sm font-semibold text-highlighted" :title="share.name">{{ share.name }}</p>
        <p class="truncate text-[13px] tabular-nums text-muted">{{ line }}</p>
      </div>
    </div>
    <div v-if="note || error" class="mt-2.5 flex items-center justify-between gap-3">
      <p v-if="error" role="alert" class="min-w-0 text-[13px] wrap-anywhere text-error">{{ error }}</p>
      <p v-else class="min-w-0 text-[13px] text-muted">{{ note }}</p>
      <UButton v-if="state === 'missing'" size="sm" color="neutral" variant="soft" class="shrink-0" :label="$t('spectra.install')" @click="install" />
      <UButton v-else-if="state === 'newer'" size="sm" color="neutral" variant="soft" class="shrink-0" :label="$t('spectra.update')" :loading="busy" @click="update" />
    </div>
  </div>
</template>

<script setup lang="ts">
import type { ChatShare } from '~/composables/useChats'
import type { LoaderType } from '~/types/launcher'

const props = defineProps<{ share: ChatShare, mine?: boolean }>()

const { t } = useI18n()
const panel = useAccountPanel()
const instances = useInstancesStore()
const createWindow = useCreateWindow()
const contentWindow = useContentWindow()
const updatePack = usePackUpdate()

const local = computed(() => instances.instances.find(i => i.share_origin?.code === props.share.code) ?? null)
const state = computed(() => {
  if (props.share.revision === null) return 'gone'
  // Whoever sent it has it, even where an older launcher left no mark on the instance.
  if (!local.value) return props.mine ? 'sent' : 'missing'
  return local.value.share_origin!.revision < props.share.revision ? 'newer' : 'current'
})
const note = computed(() => ({
  gone: t('chat.packGone'),
  sent: '',
  missing: t('spectra.pack.missing'),
  newer: t('spectra.pack.newer'),
  current: t('chat.packInstalled'),
})[state.value])
const line = computed(() => [
  props.share.mcVersion,
  props.share.loader && loaderLabel(props.share.loader as LoaderType),
  props.share.mods > 0 && t('chat.mods', { n: props.share.mods }),
].filter(Boolean).join(' · '))

const busy = ref(false)
const error = ref('')

function install() {
  panel.close()
  createWindow.openWithCode(props.share.code)
}

async function update() {
  if (!local.value) return
  busy.value = true
  error.value = ''
  try {
    if (!await updatePack(local.value, props.share.code)) return
    // From the chat window: the library in the main one shows the new version too.
    await contentWindow.announce({ instanceId: local.value?.id })
  } catch (e) {
    error.value = errorText(e)
  } finally {
    busy.value = false
  }
}
</script>
