<template>
  <UModal v-model:open="isOpen" :title="project?.title ?? $t('servers.title')" :description="project?.summary" :ui="{ content: 'max-w-lg' }">
    <template #body>
      <UAlert v-if="error" color="error" variant="subtle" icon="i-lucide-circle-alert" :description="error" />
      <div v-else-if="!project" class="flex items-center gap-2 text-sm text-muted">
        <UIcon name="i-lucide-loader-circle" class="size-4 animate-spin" />
        {{ $t('common.loading') }}
      </div>

      <div v-else class="space-y-4 text-sm">
        <div class="flex items-center gap-3">
          <img v-if="project.icon" :src="project.icon" alt="" class="size-14 shrink-0 rounded-xl object-cover">
          <span v-else class="grid size-14 shrink-0 place-items-center rounded-xl bg-elevated text-muted"><UIcon name="i-lucide-server" class="size-6" /></span>
          <div class="min-w-0 space-y-1.5">
            <button type="button" class="flex max-w-full items-center gap-2 font-mono text-highlighted hover:text-primary" :title="$t('servers.copyAddress')" @click="copyAddress">
              <span class="truncate">{{ project.server.address }}</span>
              <UIcon name="i-lucide-copy" class="size-4 shrink-0 text-muted" />
            </button>
            <ServerFacts :server="project" :latency="latency" />
          </div>
        </div>

        <p v-if="project.server.languages.length" class="text-muted">
          {{ $t('servers.languages') }}: {{ project.server.languages.map(code => languageName(code, locale)).join(', ') }}
        </p>

        <UFormField :label="$t('servers.playOn')" :help="target === NEW && project.server.pack ? $t('servers.packHint', { name: project.server.pack.title }) : undefined">
          <USelectMenu v-model="target" :items="targets" value-key="value" :search-input="targets.length > 8" :disabled="busy" class="w-full" />
        </UFormField>
        <UAlert v-if="outdated" color="warning" variant="subtle" icon="i-lucide-triangle-alert" :description="$t('servers.outdated')" />
        <p v-if="busy" class="text-muted" role="status">{{ $t('servers.preparing') }}</p>
      </div>
    </template>

    <template #footer>
      <div class="flex w-full flex-wrap justify-end gap-2">
        <UButton v-if="project" color="neutral" variant="ghost" icon="i-lucide-external-link" :label="$t('servers.openPage')" class="mr-auto" @click="openExternal(spectraApi(project.path))" />
        <UButton color="neutral" variant="ghost" :label="$t('common.close')" @click="() => { isOpen = false }" />
        <UButton v-if="project" icon="i-lucide-play" :loading="busy" :label="$t('servers.play')" @click="start" />
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import type { PingResult } from '~/types/launcher'

const { isOpen, project, error, join, createAndJoin } = useServerJoin()
const instances = useInstancesStore()
const toast = useToast()
const { t, locale } = useI18n()

const NEW = 'new'
const target = ref(NEW)
const latency = ref<number | null>(null)
/** The server a new instance is being made for; the window may show another one by then. */
const making = ref<string | null>(null)
const busy = computed(() => !!making.value && making.value === project.value?.slug)

const own = computed(() => instances.instances.filter(i => i.server === project.value?.slug))
const targets = computed(() => {
  const server = project.value
  if (!server) return []
  const version = server.server.pack ? `${server.server.pack.title} ${server.server.pack.number}` : server.server.recommended ?? server.gameVersions.at(-1) ?? ''
  const usable = instances.instances
    .filter(i => own.value.includes(i) || fitsServer(i, server))
    .sort((a, b) => Number(own.value.includes(b)) - Number(own.value.includes(a)) || (b.last_played || '').localeCompare(a.last_played || ''))
  return [
    { value: NEW, label: t('servers.newInstance', { version }) },
    ...usable.map(i => ({ value: i.id, label: `${i.name} (${i.mc_version})` })),
  ]
})
const outdated = computed(() => {
  const picked = instances.instances.find(i => i.id === target.value)
  return !!picked && !!project.value && !fitsServer(picked, project.value)
})

watch(project, async (server) => {
  latency.value = null
  if (!server) return
  target.value = own.value.find(i => fitsServer(i, server))?.id ?? NEW
  // Only the server the player opened is asked, since it learns the player's address from it.
  const { host, port } = serverQuickPlay(server.server.address)
  const answer = await invoke<PingResult>('ping_server', { host: host.replace(/^\[|\]$/g, ''), port }).catch(() => null)
  if (project.value === server) latency.value = answer?.latency_ms ?? null
}, { immediate: true })

async function copyAddress() {
  await navigator.clipboard.writeText(project.value!.server.address)
  toast.add({ title: t('common.copied'), color: 'success' })
}

async function start() {
  const server = project.value!
  if (target.value !== NEW) return join(target.value, server)
  making.value = server.slug
  try {
    await createAndJoin(server)
  } catch (e) {
    if (errorCode(e) !== 'cancelled') toast.add({ title: errorText(e), color: 'error' })
  } finally {
    making.value = null
  }
}
</script>
