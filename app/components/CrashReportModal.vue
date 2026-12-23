<template>
  <UModal v-model:open="open" :ui="{ content: 'max-w-4xl' }" :dismissible="false">
    <template #content>
      <div class="flex flex-col">
        <div class="flex items-start gap-4 border-b border-default px-5 py-4">
          <div class="mt-0.5 flex size-10 shrink-0 items-center justify-center rounded-xl bg-red-500/15">
            <UIcon name="i-lucide-triangle-alert" class="size-5 text-red-400" />
          </div>
          <div class="min-w-0 flex-1">
            <h2 class="text-base font-semibold text-white">{{ $t('crash.title') }}</h2>
            <p class="mt-0.5 truncate text-sm text-neutral-400">
              {{ subtitle }}
            </p>
          </div>
          <UBadge
            v-if="crash?.code != null"
            color="error"
            variant="subtle"
            class="mt-0.5 shrink-0 font-mono"
            :label="`exit ${crash.code}`"
          />
        </div>

        <div class="min-h-0 flex-1 px-5 py-4">
          <div aria-live="polite" class="mb-4 max-h-[30vh] space-y-3 overflow-y-auto text-sm">
            <p v-if="!causes" class="text-muted">{{ $t('crash.checking') }}</p>
            <p v-else-if="!causes.length" class="text-muted">{{ $t('crash.unknownCause') }}</p>
            <div v-for="cause in causes ?? []" :key="cause.kind">
              <p class="font-semibold text-highlighted">{{ $t(`crash.cause.${cause.kind}.title`) }}</p>
              <p class="mt-0.5 text-muted">{{ $t(`crash.cause.${cause.kind}.text`) }}</p>
              <ul v-if="cause.details.length || cause.mods.length" class="mt-1 list-inside list-disc text-toned">
                <li v-for="line in cause.details" :key="line">{{ line }}</li>
                <li v-for="mod in cause.mods" :key="mod.name">{{ cause.kind === 'damaged' && !mod.project_id ? $t('crash.ownMod', { name: mod.name }) : mod.name }}</li>
              </ul>
              <UButton
                v-if="cause.kind === 'damaged' && cause.mods.some(m => m.project_id)"
                class="mt-2" size="sm" icon="i-lucide-download" :loading="repairing" :label="$t('crash.downloadAgain')" @click="downloadAgain(cause)"
              />
            </div>
          </div>

          <div v-if="crash?.crash_report_rel" class="mb-2 flex items-center gap-2">
            <UIcon name="i-lucide-file-text" class="size-3.5 shrink-0 text-red-400" />
            <span class="truncate font-mono text-[11px] text-neutral-500">{{ crash.crash_report_rel }}</span>
          </div>

          <div v-if="contentLoading" class="flex items-center justify-center py-10">
            <UIcon name="i-lucide-loader-circle" class="size-6 animate-spin text-neutral-500" />
          </div>

          <div
            v-else-if="!crash?.crash_report_rel"
            class="flex flex-col items-center gap-2 py-10 text-center"
          >
            <UIcon name="i-lucide-file-x" class="size-8 text-neutral-600" />
            <p class="text-sm text-neutral-500">{{ $t('crash.noReport') }}</p>
          </div>

          <div
            v-else-if="loadError"
            class="flex flex-col items-center gap-2 py-10 text-center"
          >
            <UIcon name="i-lucide-circle-x" class="size-8 text-red-500/60" />
            <p class="text-sm text-neutral-500">{{ $t('crash.loadError') }}</p>
          </div>

          <div v-else class="overflow-hidden rounded-xl border border-default bg-black/40">
            <div class="flex items-center justify-between gap-2 border-b border-default px-3 py-1.5">
              <span class="truncate font-mono text-[11px] text-neutral-500">
                {{ crash.crash_report_rel?.split('/').at(-1) }}
              </span>
              <UButton
                icon="i-lucide-copy"
                color="neutral"
                variant="ghost"
                size="xs"
                square
                :title="$t('common.copy')"
                @click="copyReport"
              />
            </div>
            <pre
              ref="reportBox"
              class="max-h-[32vh] overflow-auto px-3 py-2.5 font-mono text-[11px] leading-relaxed"
            ><span
  v-for="(line, i) in coloredLines"
  :key="i"
  :class="line.cls"
  class="block whitespace-pre"
>{{ line.text }}</span></pre>
          </div>
        </div>

        <div class="flex items-center justify-between gap-2 border-t border-default px-5 py-3">
          <div class="flex items-center gap-2">
            <UButton
              v-if="crash?.crash_report_rel"
              icon="i-lucide-share-2"
              color="primary"
              variant="soft"
              size="sm"
              :loading="uploading"
              :label="$t('crash.share')"
              @click="share"
            />
            <UButton
              v-if="crash?.crash_report_rel?.startsWith('crash-reports/') && offerReport"
              :icon="sent ? 'i-lucide-check' : 'i-lucide-send'"
              color="neutral"
              variant="soft"
              size="sm"
              :loading="sending"
              :disabled="!!sent"
              :label="sent ? $t('crash.sent', { id: sent }) : $t('crash.send')"
              :title="$t('crash.sendHint')"
              @click="send"
            />
            <UButton
              v-if="crash?.crash_report_rel"
              icon="i-lucide-scroll-text"
              color="neutral"
              variant="ghost"
              size="sm"
              :label="$t('crash.openLogs')"
              @click="openLogs"
            />
            <UButton
              v-if="instanceId"
              icon="i-lucide-package-open"
              color="neutral"
              variant="ghost"
              size="sm"
              :label="$t('logs.diagnostics')"
              :title="$t('logs.diagnosticsHint')"
              @click="saveDiagnostics(instanceId, instanceName)"
            />
          </div>
          <UButton
            color="neutral"
            variant="solid"
            size="sm"
            :label="$t('crash.dismiss')"
            @click="dismiss"
          />
        </div>
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import type { Settings } from '~/types/launcher'
import { openExternal as openUrl } from '~/utils/openExternal'

const ac = useActivityCenter()
const instances = useInstancesStore()
const router = useRouter()
const toast = useToast()
const { t } = useI18n()

const open = ac.crashOpen
const instanceId = ac.crashInstance

const crash = computed(() => (instanceId.value ? ac.crashFor(instanceId.value).value : null))

const instanceName = computed(
  () => instances.instances.find(i => i.id === instanceId.value)?.name ?? instanceId.value ?? '',
)

const subtitle = computed(() => {
  if (!crash.value) return ''
  const name = instanceName.value
  return crash.value.code != null
    ? t('crash.subtitle', { name, code: crash.value.code })
    : t('crash.subtitleNoCode', { name })
})

const reportContent = ref('')
const contentLoading = ref(false)
const loadError = ref(false)
const reportBox = ref<HTMLElement | null>(null)

async function loadReport(rel: string | null) {
  reportContent.value = ''
  loadError.value = false
  if (!rel || !instanceId.value) return
  contentLoading.value = true
  try {
    reportContent.value = await invoke<string>('read_log_file', { id: instanceId.value, rel })
  } catch {
    loadError.value = true
  } finally {
    contentLoading.value = false
  }
  // What the game printed says at the end why it fell; a crash report says it at the start.
  if (rel.startsWith('logs/')) {
    await nextTick()
    reportBox.value?.scrollTo({ top: reportBox.value.scrollHeight })
  }
}

watch(
  [open, () => crash.value?.crash_report_rel],
  ([isOpen, rel]) => {
    if (isOpen) loadReport(rel ?? null)
  },
  { immediate: true },
)

function lineClass(line: string): string {
  if (/^-- (Head|Affected levels|Suspected Mods|Stack Trace|System Details)/.test(line))
    return 'text-amber-300 font-semibold'
  if (/^Description:/.test(line)) return 'text-red-300 font-semibold'
  if (/^\s*at\s|Exception|Caused by:|Error/.test(line)) return 'text-red-400'
  if (/^Time:|^Description:|^A detailed walkthrough/.test(line)) return 'text-neutral-300'
  if (/^\s*\.\.\. \d+ more/.test(line)) return 'text-neutral-500'
  if (/^-{10,}/.test(line.trim())) return 'text-neutral-600'
  return 'text-neutral-400'
}

const coloredLines = computed(() =>
  reportContent.value.split('\n').map(text => ({ text, cls: lineClass(text) })),
)

const uploading = ref(false)

async function share() {
  if (!crash.value?.crash_report_rel || !instanceId.value) return
  uploading.value = true
  try {
    const paste = await invoke<{ id: string; url: string; raw: string }>('upload_log_to_mclogs', {
      id: instanceId.value,
      rel: crash.value.crash_report_rel,
    })
    try { await navigator.clipboard.writeText(paste.url) } catch {  }
    toast.add({
      title: t('logs.shared'),
      description: paste.url,
      color: 'success',
      actions: [{ label: t('logs.openLink'), onClick: () => openUrl(paste.url) }],
    })
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    uploading.value = false
  }
}

interface Cause {
  kind: string
  details: string[]
  mods: { name: string, filename: string | null, project_id: string | null, version_id: string | null }[]
}
const causes = ref<Cause[] | null>(null)
const repairing = ref(false)
const saveDiagnostics = useDiagnostics()

watch([open, crash], async ([isOpen, report]) => {
  causes.value = null
  if (!isOpen || !report) return
  const found = await invoke<Cause[]>('explain_crash', { id: report.instance_id, rel: report.crash_report_rel }).catch(() => [])
  if (crash.value === report) causes.value = found
}, { immediate: true })

async function downloadAgain(cause: Cause) {
  repairing.value = true
  try {
    const picks = cause.mods.filter(m => m.project_id && m.version_id).map(m => ({ project_id: m.project_id, version_id: m.version_id }))
    await invoke('update_mods', { instanceId: instanceId.value, picks, loader: null, gameVersion: null })
    causes.value = causes.value?.filter(c => c !== cause) ?? null
    toast.add({ title: t('crash.downloadedAgain'), color: 'success' })
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    repairing.value = false
  }
}

const offerReport = ref(false)
const sending = ref(false)
/** The number of the report, once Spectra has it. */
const sent = ref('')

watch(crash, () => { sent.value = '' })
watch(open, async (isOpen) => {
  if (isOpen) offerReport.value = (await invoke<Settings>('get_settings').catch(() => null))?.crash_reports ?? false
}, { immediate: true })

async function send() {
  const report = crash.value
  if (!report?.crash_report_rel || !instanceId.value) return
  sending.value = true
  try {
    const id = await invoke<string>('send_crash_report', { id: instanceId.value, rel: report.crash_report_rel, code: report.code })
    if (crash.value === report) sent.value = id
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    sending.value = false
  }
}

async function openLogs() {
  if (!instanceId.value) return
  dismiss()
  await router.push(`/instance/${instanceId.value}?tab=logs&crashRel=${encodeURIComponent(crash.value?.crash_report_rel ?? '')}`)
}

async function copyReport() {
  try {
    await navigator.clipboard.writeText(reportContent.value)
    toast.add({ title: t('common.copied'), color: 'success' })
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

function dismiss() {
  if (instanceId.value) ac.clearCrash(instanceId.value)
  open.value = false
}
</script>
