<template>
  <UPopover :content="{ align: 'end' }" :ui="{ content: 'w-96' }">
    <button
      type="button"
      style="-webkit-app-region: no-drag"
      class="relative flex h-7 items-center gap-1.5 rounded-full border border-default bg-muted px-2.5 text-xs text-toned transition hover:border-(--ui-border-accented) hover:bg-elevated"
      :aria-label="$t('jobs.title')"
      :title="$t('jobs.title')"
    >
      <UIcon name="i-lucide-download" class="size-3.5" :class="active.length ? 'text-primary' : ''" />
      <span v-if="active.length" class="flex min-w-0 items-center gap-1.5">
        <span class="max-w-48 truncate">{{ active.length > 1 ? $t('activity.tasks', { n: active.length }) : title(active[0]!) }}</span>
        <span v-if="percent !== null" class="tabular-nums text-muted">{{ percent }}%</span>
      </span>
    </button>

    <template #content>
      <div class="flex items-center justify-between gap-2 px-4 pt-3 pb-2">
        <h2 class="text-sm font-semibold text-highlighted">{{ $t('jobs.title') }}</h2>
        <UButton v-if="jobs.length > active.length" size="xs" color="neutral" variant="ghost" :label="$t('jobs.clear')" @click="run(clearFinished)" />
      </div>
      <p v-if="!jobs.length" class="px-4 pb-4 text-[13px] text-muted">{{ $t('jobs.empty') }}</p>
      <div v-else class="max-h-[60vh] space-y-3 overflow-y-auto px-2 pb-3">
        <section v-for="group in groups" :key="group.key">
          <h3 class="px-2 pb-1 text-xs font-medium text-muted">{{ $t(`jobs.${group.key}`) }}</h3>
          <div v-for="job in group.jobs" :key="job.id" class="rounded-lg px-2 py-2">
            <div class="flex items-center gap-2">
              <div class="min-w-0 flex-1">
                <p class="truncate text-sm text-highlighted">{{ title(job) }}</p>
                <p class="truncate text-xs text-muted" :title="detail(job)">{{ detail(job) }}</p>
              </div>
              <template v-if="group.key === 'active'">
                <UButton
                  v-if="job.can_pause && job.state !== 'waiting'"
                  :icon="job.state === 'paused' ? 'i-lucide-play' : 'i-lucide-pause'"
                  color="neutral" variant="ghost" size="xs" square
                  :aria-label="$t(job.state === 'paused' ? 'jobs.resume' : 'jobs.pause')"
                  :title="$t(job.state === 'paused' ? 'jobs.resume' : 'jobs.pause')"
                  @click="run(() => control(job.id, job.state === 'paused' ? 'resume' : 'pause'))"
                />
                <UButton icon="i-lucide-x" color="neutral" variant="ghost" size="xs" square :aria-label="$t('common.cancel')" :title="$t('common.cancel')" @click="run(() => control(job.id, 'cancel'))" />
              </template>
            </div>
            <UProgress v-if="group.key === 'active' && job.state !== 'waiting'" :model-value="jobPercent(job)" size="xs" class="mt-1.5" :aria-label="title(job)" />
          </div>
        </section>
      </div>
    </template>
  </UPopover>
</template>

<script setup lang="ts">
const { jobs, active, control, clearFinished } = useJobs()
const instances = useInstancesStore()
const toast = useToast()
const { t } = useI18n()

type Entry = typeof jobs.value[number]

const groups = computed(() => [
  { key: 'active', jobs: active.value },
  { key: 'failed', jobs: jobs.value.filter(j => j.state === 'failed' || j.state === 'cancelled').reverse() },
  { key: 'finished', jobs: jobs.value.filter(j => j.state === 'done').reverse() },
].filter(group => group.jobs.length))

const percent = computed(() => active.value.length === 1 ? jobPercent(active.value[0]!) : null)

const instanceName = (job: Entry) => instances.instances.find(i => i.id === job.instance_id)?.name
const title = (job: Entry) => job.name || instanceName(job) || t(`jobs.kind.${job.kind}`)

function detail(job: Entry) {
  if (job.state === 'failed') return t('jobs.state.failed', { error: job.error ?? '' })
  const where = [t(`jobs.kind.${job.kind}`), instanceName(job)].filter(part => part && part !== title(job))
  if (job.state !== 'running') return [t(`jobs.state.${job.state}`), ...where].join(' · ')
  const parts = []
  if (job.total_files > 1) parts.push(t('jobs.files', { done: job.files, total: job.total_files }))
  else if (job.total_bytes) parts.push(`${fileSize(job.bytes)} / ${fileSize(job.total_bytes)}`)
  if (job.speed) {
    parts.push(`${fileSize(Math.round(job.speed))}/s`)
    const left = Math.max(0, job.total_bytes - job.bytes) / job.speed
    if (left >= 1) parts.push(t('jobs.left', { time: left < 60 ? `${Math.ceil(left)} s` : `${Math.ceil(left / 60)} min` }))
  }
  return (parts.length ? parts : [t('jobs.state.running'), ...where]).join(' · ')
}

async function run(action: () => Promise<unknown>) {
  try {
    await action()
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}
</script>
