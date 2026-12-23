<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <div class="flex shrink-0 items-center gap-2 py-3 pr-3 pl-5">
      <UButton icon="i-lucide-arrow-left" color="neutral" variant="ghost" size="sm" square class="-ml-2" :disabled="!!progress" :aria-label="$t('chat.backToChat')" :title="$t('chat.backToChat')" @click="() => { chosen ? chosen = null : emit('cancel') }" />
      <h3 class="min-w-0 flex-1 truncate text-[15px] font-semibold text-highlighted">{{ chosen?.name ?? $t('chat.sendInstance') }}</h3>
    </div>

    <!-- Not in the cloud yet: it has to be uploaded before anyone can install it. -->
    <div v-if="chosen" class="min-h-0 flex-1 overflow-y-auto px-5 pb-5">
      <p class="text-sm text-default">{{ $t('chat.uploadFirst') }}</p>
      <div v-if="previewing" class="mt-4 h-4 w-2/3 animate-pulse rounded bg-elevated" aria-hidden="true" />
      <label v-else-if="preview?.unresolved.length" class="-mx-3 mt-3 flex cursor-pointer items-start gap-3 rounded-lg px-3 py-2 transition-colors hover:bg-elevated has-focus-visible:outline-2 has-focus-visible:outline-primary">
        <input v-model="withFiles" type="checkbox" class="sr-only" :disabled="!!progress">
        <span class="mt-0.5 flex size-5 shrink-0 items-center justify-center rounded-md border" :class="withFiles ? 'border-primary bg-primary text-inverted' : 'border-(--ui-border-accented)'">
          <UIcon v-if="withFiles" name="i-lucide-check" class="size-3.5" />
        </span>
        <span class="min-w-0 flex-1">
          <span class="block text-sm font-medium tabular-nums text-highlighted">{{ $t('chat.includeFiles', { n: preview.unresolved.length, size: fileSize(preview.unresolved_bytes) }) }}</span>
          <span class="block text-[13px] text-muted">{{ $t('chat.includeFilesHint') }}</span>
        </span>
      </label>

      <div v-if="progress" class="mt-5">
        <UProgress :model-value="percent" size="sm" />
        <p class="mt-2 text-[13px] text-muted">{{ $t(`share.stage.${progress.stage}`) }}</p>
      </div>
      <p v-if="error" role="alert" class="mt-4 text-[13px] wrap-anywhere text-error">{{ error }}</p>
      <UButton class="mt-5" color="neutral" variant="soft" icon="i-lucide-cloud-upload" :label="$t('chat.uploadAndSend')" :loading="!!progress" :disabled="previewing" @click="upload" />
    </div>

    <div v-else class="min-h-0 flex-1 overflow-y-auto px-2 pb-3">
      <p v-if="error" role="alert" class="flex flex-col items-start gap-3 px-3 pb-3 text-[13px] wrap-anywhere text-error">
        {{ error }}
        <UButton v-if="!loaded" size="sm" color="neutral" variant="soft" icon="i-lucide-refresh-cw" :label="$t('common.retry')" @click="load" />
      </p>
      <div v-for="n in loaded || error ? 0 : 4" :key="n" class="flex items-center gap-3 px-3 py-2" aria-hidden="true">
        <span class="size-10 shrink-0 animate-pulse rounded-lg bg-elevated" />
        <span class="h-3.5 w-2/5 animate-pulse rounded bg-elevated" />
      </div>
      <template v-if="loaded">
        <p v-if="!instances.instances.length" class="px-3 py-2 text-[13px] text-muted">{{ $t('chat.noInstances') }}</p>
        <button
          v-for="i in instances.instances"
          :key="i.id"
          type="button"
          class="flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left transition-colors hover:bg-elevated disabled:opacity-50"
          :disabled="!!busy"
          @click="choose(i)"
        >
          <InstanceIcon :instance="i" class="size-10 shrink-0 rounded-lg" />
          <span class="min-w-0 flex-1">
            <span class="block truncate text-sm font-medium text-highlighted">{{ i.name }}</span>
            <span class="block truncate text-[13px] text-muted">{{ status(i) }}</span>
          </span>
          <UIcon v-if="busy === i.id" name="i-lucide-loader-circle" class="size-4 shrink-0 animate-spin text-muted" />
          <UIcon v-else :name="codes[i.id] ? 'i-lucide-send-horizontal' : 'i-lucide-chevron-right'" class="size-4 shrink-0 text-dimmed" />
        </button>
      </template>
    </div>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { ChatShare } from '~/composables/useChats'
import type { Instance, SharePreview, ShareResult } from '~/types/launcher'

const emit = defineEmits<{ send: [share: ChatShare], cancel: [] }>()

const STAGES = ['scanning', 'packing', 'uploading', 'finishing']

const { t } = useI18n()
const account = useSpectraAccount()
const activity = useActivityCenter()
const instances = useInstancesStore()
const contentWindow = useContentWindow()

const loaded = ref(false)
const busy = ref('')
const error = ref('')
/** The live code of each instance that has one: your own pack, or the one it came from. */
const codes = ref<Record<string, { code: string, revision: number, mine: boolean }>>({})

async function load() {
  error.value = ''
  try {
    await instances.ensureLoaded()
    const { shares } = await account.api<{ shares: PackShare[] }>('GET', '/api/shares')
    const found: typeof codes.value = {}
    await Promise.all(instances.instances.map(async (i) => {
      const own = shares.find(s => s.instance_id === i.id || s.code === i.share_origin?.code)
      if (own) {
        found[i.id] = { code: own.code, revision: own.revision, mine: true }
      } else if (i.share_origin) {
        // Somebody else's pack is passed on as theirs, so updates keep coming from them.
        const meta = await account.api<{ revision: number }>('GET', `/api/share/${i.share_origin.code}?meta`).catch(() => null)
        if (meta) found[i.id] = { code: i.share_origin.code, revision: meta.revision, mine: false }
      }
    }))
    codes.value = found
    loaded.value = true
  } catch (e) {
    error.value = errorText(e)
  }
}
onMounted(load)

function status(i: Instance) {
  const known = codes.value[i.id]
  if (!known) return t('chat.packNotShared')
  return t(known.mine ? 'chat.packShared' : 'chat.packTheirs', { n: known.revision })
}

const card = (i: Instance, code: string, revision: number): ChatShare =>
  ({ code, name: i.name, mcVersion: i.mc_version, loader: i.loader.type, mods: 0, revision })

const chosen = ref<Instance | null>(null)
const preview = ref<SharePreview | null>(null)
const previewing = ref(false)
const withFiles = ref(false)

async function choose(i: Instance) {
  const known = codes.value[i.id]
  error.value = ''
  if (known) return emit('send', card(i, known.code, known.revision))
  chosen.value = i
  preview.value = null
  previewing.value = true
  try {
    preview.value = await invoke<SharePreview>('share_preview', { id: i.id })
  } catch (e) {
    error.value = errorText(e)
  } finally {
    previewing.value = false
  }
}

const progress = ref<{ stage: string, current: number, total: number } | null>(null)
const percent = computed(() => {
  const p = progress.value
  if (!p) return 0
  const step = Math.max(0, STAGES.indexOf(p.stage))
  return Math.round(((step + (p.total ? Math.min(1, p.current / p.total) : 0)) / STAGES.length) * 100)
})

async function upload() {
  const i = chosen.value!
  error.value = ''
  progress.value = { stage: 'scanning', current: 0, total: 0 }
  const unlisten = await listen<{ stage: string, current: number, total: number }>('share://progress', (e) => {
    if (progress.value && STAGES.includes(e.payload.stage)) progress.value = e.payload
  })
  try {
    const done = await activity.withTask(t('share.working', { name: i.name }), () => invoke<ShareResult>('share_instance', {
      id: i.id,
      include: withFiles.value ? preview.value?.unresolved.map(f => f.path) ?? [] : [],
      code: null,
      base: null,
    }))
    await instances.load()
    await contentWindow.announce({ instanceId: i.id })
    emit('send', card(i, done.code, done.revision))
  } catch (e) {
    error.value = errorText(e)
  } finally {
    unlisten()
    progress.value = null
  }
}
</script>
