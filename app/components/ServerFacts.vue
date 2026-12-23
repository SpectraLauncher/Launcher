<template>
  <div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted">
    <span class="inline-flex items-center gap-1.5 font-medium text-default" :title="state">
      <span class="size-2 shrink-0 rounded-full" :class="info.status?.online ? 'bg-success' : info.status ? 'bg-error' : 'bg-accented'" aria-hidden="true" />
      <span class="tabular-nums">{{ info.status?.online ? `${compactNumber(info.status.players)} / ${compactNumber(info.status.max)}` : state }}</span>
    </span>
    <span v-if="latency !== null && latency !== undefined" class="tabular-nums" :class="latency < 150 ? 'text-success' : latency < 250 ? 'text-warning' : 'text-error'">{{ latency }} ms</span>
    <span class="inline-flex items-center gap-1 tabular-nums" :title="$t('servers.plays', { n: info.plays })"><UIcon name="i-lucide-play" class="size-3" />{{ compactNumber(info.plays) }}</span>
    <span v-if="info.region" class="rounded-md bg-elevated px-1.5 py-0.5">{{ $t(`servers.regions.${info.region}`) }}</span>
    <span v-if="info.pack" class="inline-flex min-w-0 items-center gap-1.5">
      <img v-if="info.pack.icon" :src="info.pack.icon" alt="" class="size-4 rounded">
      <UIcon v-else name="i-lucide-package" class="size-3.5" />
      <span class="max-w-48 truncate">{{ info.pack.title }}</span>
    </span>
    <span v-else-if="info.recommended" class="tabular-nums">{{ info.recommended }}</span>
  </div>
</template>

<script setup lang="ts">
import type { ListedServer } from '~/utils/servers'

const props = defineProps<{ server: ListedServer, latency?: number | null }>()
const { t } = useI18n()
const info = computed(() => props.server.server)
const state = computed(() => {
  const status = info.value.status
  return status?.online ? t('servers.playersOnline', { n: status.players }) : t(status ? 'servers.offline' : 'servers.unchecked')
})
</script>
