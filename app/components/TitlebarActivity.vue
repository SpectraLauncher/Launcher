<template>
  <div class="flex items-center gap-2">
    <button
      v-if="updater.available.value && updater.status.value !== 'downloading' && updater.status.value !== 'ready'"
      type="button"
      style="-webkit-app-region: no-drag"
      class="flex h-7 items-center gap-1.5 rounded-full border border-primary/40 bg-primary/15 px-3 text-xs font-medium text-primary transition hover:border-primary/70 hover:bg-primary/25"
      :title="$t('update.available', { version: updater.newVersion.value })"
      @click="updater.downloadAndInstall()"
    >
      <UIcon name="i-lucide-download" class="size-3.5 shrink-0" />
      <span class="shrink-0">{{ $t('update.titlebarReady', { version: updater.newVersion.value }) }}</span>
    </button>

    <button
      v-if="openWorld"
      type="button"
      style="-webkit-app-region: no-drag"
      class="flex h-7 items-center gap-1.5 rounded-full border border-primary/40 bg-primary/15 px-3 text-xs font-medium text-primary transition hover:border-primary/70 hover:bg-primary/25"
      :title="nameFor(openWorld)"
      @click="() => { friendWorld.inviting.value = openWorld! }"
    >
      <UIcon name="i-lucide-user-plus" class="size-3.5 shrink-0" />
      <span class="shrink-0">{{ $t('friendWorld.inviteFriends') }}</span>
    </button>

    <component
      v-if="view"
      :is="clickable ? 'button' : 'div'"
      :type="clickable ? 'button' : undefined"
      style="-webkit-app-region: no-drag"
      class="flex h-7 items-center gap-2 rounded-full border border-default bg-muted px-3 text-xs transition"
      :class="clickable ? 'cursor-pointer hover:border-(--ui-border-accented) hover:bg-elevated' : ''"
      :title="clickable ? $t('activity.openLogs') : view.label"
      @click="onClick"
    >
      <template v-if="view.kind === 'install'">
        <UIcon name="i-lucide-loader-circle" class="size-3.5 shrink-0 animate-spin text-primary" />
        <span class="max-w-48 truncate text-neutral-200">{{ view.label }}</span>
        <span v-if="view.percent !== null" class="shrink-0 tabular-nums text-neutral-400">{{ view.percent }}%</span>
        <span class="relative h-1 w-14 shrink-0 overflow-hidden rounded-full bg-accented">
          <span
            class="absolute inset-y-0 left-0 rounded-full bg-primary transition-[width] duration-200"
            :style="{ width: (view.percent ?? 0) + '%' }"
          />
        </span>
      </template>

      <template v-else-if="view.kind === 'task'">
        <UIcon name="i-lucide-loader-circle" class="size-3.5 shrink-0 animate-spin text-primary" />
        <span class="max-w-64 truncate text-neutral-200">{{ view.label }}</span>
      </template>

      <template v-else>
        <span class="size-2 shrink-0 rounded-full bg-primary" />
        <span class="max-w-56 truncate text-neutral-200">{{ view.label }}</span>
      </template>

      <UIcon v-if="clickable" name="i-lucide-scroll-text" class="size-3.5 shrink-0 text-neutral-500" />
    </component>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'

const ac = useActivityCenter()
const instances = useInstancesStore()
const updater = useAutoUpdate()
const { active: jobs } = useJobs()
const friendWorld = useFriendWorld()
const openWorld = computed(() => Object.keys(friendWorld.open.value)[0])
const { t } = useI18n()

const nameFor = (id: string) =>
  instances.instances.find(i => i.id === id)?.name ?? t('activity.unknownInstance')

interface View {
  kind: 'install' | 'task' | 'running'
  label: string
  percent: number | null
}

const runningInstance = computed(() => ac.list.value.find(a => a.kind === 'running')?.instanceId ?? null)
const view = computed<View | null>(() => {
  const top = ac.top.value
  const labels = ac.taskLabels.value

  if (updater.status.value === 'downloading' || updater.status.value === 'ready') {
    const label = updater.status.value === 'ready' ? t('update.ready') : t('update.titlebar')
    return { kind: 'install', label, percent: updater.status.value === 'ready' ? 100 : updater.progress.value }
  }
  // What JobsButton lists is not repeated here.
  const listed = jobs.value.length > 0
  if (top?.kind === 'install' && !listed) {
    const percent = top.total > 0 ? Math.min(100, Math.round((top.current / top.total) * 100)) : null
    return { kind: 'install', label: t('activity.downloading', { name: nameFor(top.instanceId) }), percent }
  }
  if (labels.length && !listed) {
    const label = labels.length > 1 ? t('activity.tasks', { n: labels.length }) : labels[0]!
    return { kind: 'task', label, percent: null }
  }
  if (runningInstance.value) {
    return { kind: 'running', label: t('activity.running', { name: nameFor(runningInstance.value) }), percent: null }
  }
  return null
})

const clickable = computed(() => runningInstance.value !== null)

function onClick() {
  if (!clickable.value) return
  void invoke('open_console_window', { id: runningInstance.value }).catch(() => {})
}
</script>
